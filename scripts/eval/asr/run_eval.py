"""Evalua el reconocedor streaming local (dictum-cli) sobre grabaciones propias.

Mide WER, palabras perdidas al inicio/final, deteccion de preguntas (signo '?'/'¿'
en la salida) y rasgos de F0 (subida final) para sugerir umbrales de prosodia.

Uso tipico:
  python -I -X utf8 run_eval.py --audio-dir %LOCALAPPDATA%\\dictum-eval\\audio --language auto,es
"""
import argparse
import datetime as dt
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import unicodedata
import wave
from collections import defaultdict
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent.parent
LOCAL = Path(os.environ.get("LOCALAPPDATA", str(Path.home())))
NEW_CLI = REPO / "src-tauri" / "target" / "release" / "dictum-cli.exe"
OLD_CLI = LOCAL / "dictum" / "dictum-cli.exe"
DEFAULT_MODELS = Path(r"D:\Proyectos\transcriptor-prueba\data\models")

# ---------------------------------------------------------------- frases


def load_phrases(path):
    """Acepta lista de items {id,category,text,is_question} o dict id->texto."""
    with open(path, encoding="utf-8-sig") as f:
        data = json.load(f)
    out = {}
    if isinstance(data, dict):
        prefix_cat = {"q": "yesno", "s": "yesno", "w": "wh", "i": "indirect", "m": "mixed"}
        for k, text in data.items():
            out[k] = {
                "id": k,
                "category": prefix_cat.get(k[:1], "other"),
                "text": text,
                "is_question": "¿" in text or "?" in text,
            }
    else:
        for it in data:
            out[it["id"]] = it
    return out


def file_key(stem):
    """p01_t2 -> p01 ; q01 -> q01."""
    return re.sub(r"_t\d+$", "", stem)


# ---------------------------------------------------------------- texto


def normalize(text, strip_accents=True):
    t = text.lower()
    if strip_accents:
        t = "".join(c for c in unicodedata.normalize("NFD", t) if unicodedata.category(c) != "Mn")
    t = re.sub(r"[^\w\s]", " ", t, flags=re.UNICODE).replace("_", " ")
    return t.split()


def edit_distance(a, b):
    prev = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        cur = [i]
        for j, y in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (x != y)))
        prev = cur
    return prev[-1]


def wer(ref, hyp):
    if not ref:
        return 0.0 if not hyp else 1.0
    return edit_distance(ref, hyp) / len(ref)


def word_lost(ref, hyp):
    """(primera perdida, ultima perdida). Tolera 1 posicion de desplazamiento."""
    if not ref:
        return False, False
    first = not hyp or (ref[0] != hyp[0] and ref[0] not in hyp[:2])
    last = not hyp or (ref[-1] != hyp[-1] and ref[-1] not in hyp[-2:])
    return first, last


def predicted_question(text):
    return "?" in text or "¿" in text


# ---------------------------------------------------------------- F0 (port de f0.py)

SR = 16000
FRAME, HOP = 640, 160  # 40 ms, 10 ms
FMIN, FMAX = 70.0, 400.0


def read_wav(path):
    with wave.open(str(path)) as w:
        if w.getframerate() != SR or w.getnchannels() != 1 or w.getsampwidth() != 2:
            raise ValueError(f"se esperaba 16 kHz mono 16 bit, hay {w.getframerate()} Hz/{w.getnchannels()}ch/{8*w.getsampwidth()}bit")
        return np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0


def f0_track(x):
    out = []
    lo, hi = int(SR / FMAX), int(SR / FMIN)
    for i in range(0, len(x) - FRAME, HOP):
        f = x[i:i + FRAME] - x[i:i + FRAME].mean()
        e = float(np.dot(f, f))
        if e < 1e-4:
            out.append(0.0)
            continue
        ac = np.correlate(f, f, "full")[FRAME - 1:]
        ac /= ac[0]
        lag = lo + int(np.argmax(ac[lo:hi]))
        out.append(SR / lag if ac[lag] > 0.45 else 0.0)
    return np.array(out)


def f0_features(path):
    try:
        f = f0_track(read_wav(path))
    except Exception as e:  # noqa: BLE001
        return {"error": str(e)}
    voiced = np.nonzero(f)[0]
    if len(voiced) < 20:
        return {"voiced_ms": int(len(voiced) * 10), "end_vs_body_st": None, "final_slope_st": None}
    last = voiced[-1]
    tail = f[max(0, last - 30):last + 1]
    tail = tail[tail > 0]
    body = f[voiced[0]:max(voiced[0] + 1, last - 30)]
    body = body[body > 0]
    if len(tail) < 8 or len(body) == 0:
        return {"voiced_ms": int(len(voiced) * 10), "end_vs_body_st": None, "final_slope_st": None}
    st = lambda a, b: 12 * np.log2(a / b)  # noqa: E731
    return {
        "voiced_ms": int(len(voiced) * 10),
        "end_vs_body_st": round(float(st(np.median(tail[-8:]), np.median(body))), 2),
        "final_slope_st": round(float(st(np.median(tail[-8:]), np.median(tail[:8]))), 2),
    }


# ---------------------------------------------------------------- stderr de prosodia

PROS_KEYS = ("voiced_ms", "end_vs_body_st", "final_slope_st", "excursion_st", "end_vs_med_st", "rising", "falling", "asr_q")
KV = re.compile(r"(voiced_ms|end_vs_body_st|final_slope_st|excursion_st|end_vs_med_st|rising|falling|asr_q)\s*[=:]\s*([-+]?\w[\w.+-]*)", re.I)


def parse_prosody(stderr):
    """Una entrada por linea que contenga al menos una clave conocida. Tolerante."""
    segs = []
    for line in stderr.splitlines():
        found = {k.lower(): v for k, v in KV.findall(line)}
        if not found:
            continue
        seg = {}
        for k, v in found.items():
            if k in ("rising", "falling", "asr_q"):
                seg[k] = None if v.lower() == "none" else v.lower() in ("true", "1", "yes", "si")
            else:
                try:
                    seg[k] = float(v)
                except ValueError:
                    seg[k] = None
        segs.append(seg)
    return segs


# ---------------------------------------------------------------- CLI


class Sandbox:
    """DICTUM_DATA_DIR temporal con junction 'models' -> modelos reales."""

    def __init__(self, models):
        self.models = Path(models)
        self.root = Path(tempfile.mkdtemp(prefix="dictum-eval-"))
        self.junction = self.root / "models"

    def __enter__(self):
        if not self.models.is_dir():
            raise SystemExit(f"No existe el directorio de modelos: {self.models}")
        r = subprocess.run(["cmd", "/c", "mklink", "/J", str(self.junction), str(self.models)],
                           capture_output=True, text=True)
        if r.returncode != 0:
            raise SystemExit(f"No se pudo crear la junction: {r.stdout} {r.stderr}")
        return self

    def __exit__(self, *a):
        # NUNCA borrar recursivamente a traves de la junction: se quita con rmdir (sin /s).
        if self.junction.exists() or os.path.lexists(self.junction):
            subprocess.run(["cmd", "/c", "rmdir", str(self.junction)], capture_output=True)
        if os.path.lexists(self.junction):
            print(f"AVISO: no se pudo quitar la junction {self.junction}; NO se borra {self.root}", file=sys.stderr)
            return
        shutil.rmtree(self.root, ignore_errors=True)  # ya sin junction: seguro


def run_cli(cli, sandbox, wav, language, model="nemotron-streaming", legacy_provider=False):
    args = [str(cli), "transcribe", "--model", model]
    if legacy_provider:
        args += ["--provider", "offline"]
    if language and language != "auto":
        args += ["--language", language]
    args.append(str(wav))
    env = dict(os.environ, DICTUM_DATA_DIR=str(sandbox.root), DICTUM_LOCAL_TIMINGS="1")
    t0 = time.perf_counter()
    p = subprocess.run(args, capture_output=True, env=env, timeout=300)
    ms = int((time.perf_counter() - t0) * 1000)
    out = p.stdout.decode("utf-8", "replace").strip()
    err = p.stderr.decode("utf-8", "replace")
    return out, err, ms, p.returncode


# ---------------------------------------------------------------- metricas


def prf(rows):
    tp = sum(1 for r in rows if r["is_question"] and r["pred_question"])
    fp = sum(1 for r in rows if not r["is_question"] and r["pred_question"])
    fn = sum(1 for r in rows if r["is_question"] and not r["pred_question"])
    tn = sum(1 for r in rows if not r["is_question"] and not r["pred_question"])
    p = tp / (tp + fp) if tp + fp else None
    rc = tp / (tp + fn) if tp + fn else None
    f1 = 2 * p * rc / (p + rc) if p and rc else (0.0 if p is not None and rc is not None else None)
    return {"n": len(rows), "tp": tp, "fp": fp, "fn": fn, "tn": tn, "precision": p, "recall": rc, "f1": f1}


def best_threshold(rows, feat):
    q = [r["f0"][feat] for r in rows if r["is_question"] and r.get("f0", {}).get(feat) is not None]
    s = [r["f0"][feat] for r in rows if not r["is_question"] and r.get("f0", {}).get(feat) is not None]
    if not q or not s:
        return None
    vals = sorted(set(q + s))
    cands = [(a + b) / 2 for a, b in zip(vals, vals[1:])] or [vals[0]]
    best = None
    for c in cands:
        acc = (sum(v > c for v in q) + sum(v <= c for v in s)) / (len(q) + len(s))
        if best is None or acc > best[1]:
            best = (c, acc)
    return {"q_mean": statistics.mean(q), "s_mean": statistics.mean(s), "nq": len(q), "ns": len(s),
            "threshold": round(best[0], 2), "accuracy": round(best[1], 3)}


def fmt(v, pct=False):
    if v is None:
        return "-"
    return f"{v*100:.0f}%" if pct else (f"{v:.2f}" if isinstance(v, float) else str(v))


def build_report(runs, meta):
    L = ["# Informe de evaluacion ASR (entonacion de preguntas)", ""]
    for k, v in meta.items():
        L.append(f"- {k}: `{v}`")
    L.append("")
    for lang, rows in runs.items():
        ok = [r for r in rows if r["rc"] == 0]
        L += [f"## Idioma: {lang}", "", f"Archivos: {len(rows)} (con error de CLI: {len(rows) - len(ok)})", ""]
        if not ok:
            continue
        wers = [r["wer"] for r in ok]
        lat = [r["ms"] for r in ok]
        L += [
            f"- WER normalizado medio: {statistics.mean(wers)*100:.1f}% (mediana {statistics.median(wers)*100:.1f}%)",
            f"- Primera palabra perdida: {sum(r['first_lost'] for r in ok)}/{len(ok)}; "
            f"ultima palabra perdida: {sum(r['last_lost'] for r in ok)}/{len(ok)}",
            f"- Latencia por archivo (ms, incluye arranque del CLI): media {statistics.mean(lat):.0f}, "
            f"mediana {statistics.median(lat):.0f}, max {max(lat)}",
            "",
        ]
        g = prf(ok)
        L += ["### Deteccion de pregunta (global)", "",
              "| n | TP | FP | FN | TN | precision | recall | F1 |", "|---|---|---|---|---|---|---|---|",
              f"| {g['n']} | {g['tp']} | {g['fp']} | {g['fn']} | {g['tn']} | {fmt(g['precision'],1)} | {fmt(g['recall'],1)} | {fmt(g['f1'],1)} |", ""]
        L += ["### Por categoria", "",
              "| categoria | n | WER | TP | FP | FN | TN | precision | recall | F1 |", "|---|---|---|---|---|---|---|---|---|---|"]
        cats = defaultdict(list)
        for r in ok:
            cats[r["category"]].append(r)
        for c, rs in sorted(cats.items()):
            m = prf(rs)
            L.append(f"| {c} | {m['n']} | {statistics.mean(x['wer'] for x in rs)*100:.0f}% | {m['tp']} | {m['fp']} | {m['fn']} | {m['tn']} | "
                     f"{fmt(m['precision'],1)} | {fmt(m['recall'],1)} | {fmt(m['f1'],1)} |")
        L.append("")
        yn = cats.get("yesno", [])
        if yn:
            m = prf(yn)
            L += ["### Pares si/no (mismas palabras, solo entonacion)", "",
                  f"- Preguntas reconocidas como pregunta (recall): {m['tp']}/{m['tp']+m['fn']}",
                  f"- Afirmaciones marcadas como pregunta (falsos positivos): {m['fp']}/{m['fp']+m['tn']}", ""]
        fp_rows = [r for r in ok if not r["is_question"] and r["pred_question"]]
        L += [f"### Falsas preguntas (afirmaciones/trampas/exclamativas con '?'): {len(fp_rows)}", ""]
        for r in fp_rows:
            L.append(f"- `{r['file']}` [{r['category']}] ref: {r['ref']} | asr: {r['asr']}")
        L.append("")
        # Prosodia numpy
        L += ["### Prosodia (F0 numpy, semitonos)", ""]
        for feat in ("end_vs_body_st", "final_slope_st"):
            for scope, rs in (("pares si/no", yn), ("todas", ok)):
                b = best_threshold(rs, feat)
                if b:
                    L.append(f"- `{feat}` ({scope}): media preguntas {b['q_mean']:.2f} (n={b['nq']}), media afirmaciones {b['s_mean']:.2f} (n={b['ns']}); "
                             f"mejor umbral unico `> {b['threshold']}` con exactitud {b['accuracy']*100:.0f}%")
                else:
                    L.append(f"- `{feat}` ({scope}): datos insuficientes")
        L.append("")
        pros = [r for r in ok if r["prosody"]]
        if pros:
            L += ["### Prosodia reportada por el CLI (stderr, ultimo segmento)", "",
                  "| archivo | pregunta real | voiced_ms | end_vs_body_st | final_slope_st | rising |", "|---|---|---|---|---|---|"]
            for r in pros:
                s = r["prosody"][-1]
                L.append(f"| {r['file']} | {'si' if r['is_question'] else 'no'} | {fmt(s.get('voiced_ms'))} | {fmt(s.get('end_vs_body_st'))} | {fmt(s.get('final_slope_st'))} | {s.get('rising', '-')} |")
            L.append("")
            for feat in ("end_vs_body_st", "final_slope_st"):
                for r in pros:
                    r.setdefault("f0", {})
                tmp = [{"is_question": r["is_question"], "f0": {feat: r["prosody"][-1].get(feat)}} for r in pros]
                b = best_threshold(tmp, feat)
                if b:
                    L.append(f"- CLI `{feat}`: preguntas {b['q_mean']:.2f}, afirmaciones {b['s_mean']:.2f}; mejor umbral `> {b['threshold']}` ({b['accuracy']*100:.0f}%)")
            L.append("")
        else:
            L += ["_El CLI no emitio lineas de prosodia por stderr (version antigua o sin DICTUM_LOCAL_TIMINGS)._", ""]
        L += ["### Detalle por archivo", "",
              "| archivo | cat | q? | pred? | WER | 1a | ult | ms | end_vs_body | slope | texto reconocido |",
              "|---|---|---|---|---|---|---|---|---|---|---|"]
        for r in sorted(ok, key=lambda x: x["file"]):
            f0 = r.get("f0", {})
            L.append(f"| {r['file']} | {r['category']} | {'si' if r['is_question'] else 'no'} | {'si' if r['pred_question'] else 'no'} | "
                     f"{r['wer']*100:.0f}% | {'X' if r['first_lost'] else ''} | {'X' if r['last_lost'] else ''} | {r['ms']} | "
                     f"{fmt(f0.get('end_vs_body_st'))} | {fmt(f0.get('final_slope_st'))} | {r['asr'].replace('|', '/')} |")
        L.append("")
    return "\n".join(L)


# ---------------------------------------------------------------- main


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cli", help="ruta a dictum-cli.exe (defecto: build nuevo si existe, si no el instalado)")
    ap.add_argument("--models", default=str(DEFAULT_MODELS))
    ap.add_argument("--language", default="auto", help="lista separada por comas, p.ej. auto,es")
    ap.add_argument("--audio-dir", default=str(LOCAL / "dictum-eval" / "audio"))
    ap.add_argument("--phrases", default=str(HERE / "phrases.json"))
    ap.add_argument("--out", help="directorio de salida (defecto: %%LOCALAPPDATA%%\\dictum-eval\\reports\\<timestamp>)")
    ap.add_argument("--keep-accents", action="store_true", help="el WER distingue acentos (por defecto se ignoran)")
    ap.add_argument("--model", default="nemotron-streaming", help="modelo local (p.ej. whisper-small, whisper-turbo-q5)")
    ap.add_argument("--label", default="", help="etiqueta libre para el informe (p.ej. antes/despues)")
    a = ap.parse_args()

    cli = Path(a.cli) if a.cli else (NEW_CLI if NEW_CLI.exists() else OLD_CLI)
    if not cli.exists():
        raise SystemExit(f"No existe el CLI: {cli}")
    help_output = subprocess.run([str(cli), "transcribe", "--help"], capture_output=True, timeout=10, check=True)
    legacy_provider = b"--provider" in help_output.stdout
    phrases = load_phrases(a.phrases)
    audio = Path(a.audio_dir)
    wavs = sorted(audio.glob("*.wav"))
    if not wavs:
        raise SystemExit(f"No hay WAV en {audio}")
    out = Path(a.out) if a.out else LOCAL / "dictum-eval" / "reports" / dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    out.mkdir(parents=True, exist_ok=True)
    langs = [x.strip() for x in a.language.split(",") if x.strip()]

    # F0 una sola vez por archivo
    f0s = {}
    for w in wavs:
        f0s[w.name] = f0_features(w)

    runs = {}
    with Sandbox(a.models) as sb:
        for lang in langs:
            rows = []
            for w in wavs:
                key = file_key(w.stem)
                ph = phrases.get(key)
                if not ph:
                    print(f"[omitido] {w.name}: id '{key}' no esta en las frases", file=sys.stderr)
                    continue
                asr, err, ms, rc = run_cli(cli, sb, w, lang, a.model, legacy_provider=legacy_provider)
                ref_t, hyp_t = normalize(ph["text"], not a.keep_accents), normalize(asr, not a.keep_accents)
                fl, ll = word_lost(ref_t, hyp_t)
                row = {
                    "file": w.name, "id": key, "category": ph["category"], "ref": ph["text"], "asr": asr,
                    "is_question": bool(ph["is_question"]), "pred_question": predicted_question(asr),
                    "wer": wer(ref_t, hyp_t), "first_lost": fl, "last_lost": ll, "ms": ms, "rc": rc,
                    "f0": f0s[w.name], "prosody": parse_prosody(err),
                }
                if rc != 0:
                    row["stderr_tail"] = err[-300:]
                rows.append(row)
                print(f"[{lang}] {w.name} {ms}ms rc={rc}", file=sys.stderr)
            runs[lang] = rows

    meta = {"cli": cli, "model": a.model, "label": a.label, "audio_dir": audio, "models": a.models, "phrases": a.phrases,
            "fecha": dt.datetime.now().isoformat(timespec="seconds"),
            "acentos": "distinguidos" if a.keep_accents else "ignorados"}
    (out / "results.json").write_text(json.dumps({"meta": {k: str(v) for k, v in meta.items()}, "runs": runs},
                                                 ensure_ascii=False, indent=2), encoding="utf-8")
    (out / "report.md").write_text(build_report(runs, meta), encoding="utf-8")
    print(f"Informe: {out / 'report.md'}")


if __name__ == "__main__":
    main()
