"""Calibra/valida el criterio de subida final (f0_yin.py) en dos folds (t1 <-> t2) y
compara reglas de fusion con el '?' propio de Nemotron (results.json de run_eval.py).

  python -I -X utf8 eval_folds.py --results %LOCALAPPDATA%\\dictum-eval\\reports\\base-usuario
"""
import argparse
import json
import os
import re
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import f0_yin as Y  # noqa: E402

YESNO = {f"p{n:02d}": n % 2 == 1 for n in range(1, 13)}
SLOPE_DN = -2.0  # "cayendo" exige ademas pendiente final claramente negativa (st/s)
FIXED = (2.0, -1.0)  # umbrales por defecto elegidos para el port a Rust
TAG_WORDS ={"verdad", "no", "cierto", "vale", "eh", "ok", "sí", "si"}


def features_for(path):
    x = Y.read_wav(path)
    f0, _ = Y.f0_track(x)
    f0 = Y.clean_track(f0)
    return Y.features(f0), x, f0


def pause_cuts(x, min_gap_ms=200):
    """Frames (10 ms) donde empieza una pausa interna >= min_gap_ms dentro del habla."""
    n = len(x) // Y.HOP
    rms = np.array([np.sqrt(np.mean(x[i * Y.HOP:(i + 1) * Y.HOP] ** 2)) for i in range(n)])
    act = rms > max(rms.max() * 0.04, 1e-3)
    idx = np.nonzero(act)[0]
    if len(idx) == 0:
        return []
    cuts, i = [], idx[0]
    while i <= idx[-1]:
        if not act[i]:
            j = i
            while j < n and not act[j]:
                j += 1
            if (j - i) * 10 >= min_gap_ms and j <= idx[-1]:
                cuts.append(i)
            i = j
        else:
            i += 1
    return cuts


def decide(ft, t_up, t_dn):
    r = ft["rise_st"]
    if r is None:
        return None
    if r >= t_up:
        return "up"
    if r <= t_dn and (ft["slope_st_s"] or 0.0) <= SLOPE_DN:
        return "down"
    return "flat"


def pct(a, b):
    return f"{a}/{b}"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--results", required=True)
    ap.add_argument("--audio-dir", default=str(Path(os.environ["LOCALAPPDATA"]) / "dictum-eval" / "audio"))
    a = ap.parse_args()
    res = json.load(open(Path(a.results) / "results.json", encoding="utf-8"))
    rows = {r["file"][:-4]: r for r in next(iter(res["runs"].values()))}
    feats, audio = {}, {}
    for name in rows:
        feats[name], audio[name], _ = features_for(Path(a.audio_dir) / f"{name}.wav")

    def key(n):
        return n.split("_")[0]

    def take(fold):
        return [n for n in rows if n.endswith(f"_{fold}")]

    def nem_tag(n):  # el '?' de Nemotron solo envuelve una etiqueta (¿verdad?)
        m = re.findall(r"¿([^¿?]*)\?", rows[n]["asr"])
        return bool(m) and all(len(w.split()) <= 2 and w.strip().lower() in TAG_WORDS for w in m)

    # '?' que el reconocedor emitio por si solo (el CLI nuevo lo informa como asr_q=); con un
    # informe antiguo, sin lineas de prosodia, 'pred_question' mezclaria el '?' de la prosodia vieja.
    nem_q = {n: any(p.get("asr_q") for p in rows[n]["prosody"]) or (not rows[n]["prosody"] and rows[n]["pred_question"]) for n in rows}

    def calibrate(names):
        yn = [n for n in names if key(n) in YESNO and feats[n]["rise_st"] is not None]
        qs = [feats[n]["rise_st"] for n in yn if YESNO[key(n)]]
        ss = [feats[n]["rise_st"] for n in names if not rows[n]["is_question"] and feats[n]["rise_st"] is not None]
        # t_up: sin falsos positivos en calibracion, con margen fijo de 2 st sobre la peor afirmacion
        t_up = max(ss) + 2.0
        # t_dn: entre el peor '?' correcto de Nemotron y el mejor '?' falso
        good = [feats[n]["rise_st"] for n in names if nem_q[n] and rows[n]["is_question"] and not nem_tag(n) and feats[n]["rise_st"] is not None]
        bad = [feats[n]["rise_st"] for n in names if nem_q[n] and not rows[n]["is_question"] and feats[n]["rise_st"] is not None]
        t_dn = (min(good) + max(bad)) / 2 if good and bad else -1.5
        return round(t_up, 2), round(t_dn, 2), qs, ss

    def evaluate(names, t_up, t_dn):
        out = {"a": [0, 0, 0, 0], "b": [0, 0, 0, 0], "c": [0, 0, 0, 0], "n": [0, 0, 0, 0]}  # tp fp fn tn
        for n in names:
            if key(n) not in YESNO:
                continue
            truth = YESNO[key(n)]
            d = decide(feats[n], t_up, t_dn)
            pa = d == "up"
            pb = nem_q[n] or pa
            pc = (nem_q[n] and not (d == "down" and not nem_tag(n))) or pa
            for k, p in (("a", pa), ("b", pb), ("c", pc), ("n", nem_q[n])):
                i = (0 if p else 2) if truth else (1 if p else 3)
                out[k][i] += 1
        return out

    def line(k, v):
        tp, fp, fn, tn = v
        acc = (tp + tn) / sum(v)
        pr = tp / (tp + fp) if tp + fp else float("nan")
        rc = tp / (tp + fn) if tp + fn else float("nan")
        return f"  {k}: TP={tp} FP={fp} FN={fn} TN={tn} acc={acc:.0%} prec={pr:.0%} rec={rc:.0%}"

    print("Rasgo rise_st (semitonos) por archivo yes/no:")
    for n in sorted(rows):
        if key(n) in YESNO:
            print(f"  {n} {'Q' if YESNO[key(n)] else '-'} rise={feats[n]['rise_st']} slope={feats[n]['slope_st_s']} nem={'?' if nem_q[n] else '.'}")
    for cal, val in (("t1", "t2"), ("t2", "t1")):
        t_up, t_dn, qs, ss = calibrate(take(cal))
        print(f"\n== calibra {cal} -> valida {val}: t_up={t_up} t_dn={t_dn}")
        for tag, names in (("calibracion", take(cal)), ("validacion", take(val))):
            print(f" {tag} ({'yes/no'}):")
            for k, v in evaluate(names, t_up, t_dn).items():
                print(line({"a": "a prosodia sola", "b": "b Nemotron OR prosodia", "c": "c Nemotron-si-no-baja + prosodia", "n": "Nemotron solo"}[k], v))
        # falsos positivos en indirectas, trampas y mitad afirmativa de p21 (prosodia up)
        names = take(val)
        fps = []
        for n in names:
            if rows[n]["category"] in ("indirect", "trap") or key(n) in ("p17", "p24", "p25"):
                if decide(feats[n], t_up, t_dn) == "up":
                    fps.append(n)
        print(f" FP prosodia en p17/p24/p25 ({val}): {fps or 'ninguno'}")
        # p21: mitad afirmativa = audio hasta la primera pausa interna
        for n in names:
            if key(n) == "p21":
                cuts = pause_cuts(audio[n])
                if not cuts:
                    print(f"  p21 {n}: sin pausa interna detectable")
                    continue
                f0, _ = Y.f0_track(audio[n][: cuts[0] * Y.HOP + 800])
                ft = Y.features(Y.clean_track(f0))
                print(f"  p21 {n}: primera mitad rise={ft['rise_st']} -> {decide(ft, t_up, t_dn)}; pausas en frames {cuts}")
    # umbrales fijos (los del port a Rust), sobre todos los datos y por fold
    t_up, t_dn = FIXED
    print(f"\n== umbrales fijos t_up={t_up} t_dn={t_dn} slope_dn={SLOPE_DN}")
    for tag, names in (("todo", list(rows)), ("t1", take("t1")), ("t2", take("t2"))):
        print(f" {tag}:")
        for k, v in evaluate(names, t_up, t_dn).items():
            print(line(k, v))
    for n in sorted(rows):
        if key(n) in ("p13", "p17", "p21", "p23", "p24", "p25"):
            print(f"  {n} q={rows[n]['is_question']} rise={feats[n]['rise_st']} slope={feats[n]['slope_st_s']} -> {decide(feats[n], t_up, t_dn)} nem={'?' if nem_q[n] else '.'}")


if __name__ == "__main__":
    main()
