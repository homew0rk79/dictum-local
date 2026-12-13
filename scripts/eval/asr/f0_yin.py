"""Tracker de F0 robusto (YIN/CMNDF + Viterbi) y rasgos de subida final.

Prototipo en Python del algoritmo que se porta a src-tauri/src/transcribe/prosody.rs.
Solo numpy. No registra texto ni audio.

  python -I -X utf8 f0_yin.py --audio-dir %LOCALAPPDATA%\\dictum-eval\\audio
"""
import argparse
import json
import os
import re
import wave
from pathlib import Path

import numpy as np

SR = 16000
HOP = 160
W = 512            # ventana de integracion YIN (32 ms)
TAU_MIN = 32       # 500 Hz
TAU_MAX = 320      # 50 Hz
VOICED_CMNDF = 0.50
CAND_CMNDF = 0.60
JUMP_COST = 0.06   # coste por semitono de salto entre frames consecutivos
MAX_JUMP_ST = 7.0


def read_wav(path):
    with wave.open(str(path)) as w:
        assert w.getframerate() == SR and w.getnchannels() == 1 and w.getsampwidth() == 2
        return np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0


def cmndf(frame):
    """Diferencia YIN normalizada (cumulative mean normalized difference) para tau 0..TAU_MAX."""
    x = frame[: W + TAU_MAX]
    cs = np.concatenate(([0.0], np.cumsum(x.astype(np.float64) ** 2)))
    n = len(x)
    # d(tau) = sum_j (x[j]-x[j+tau])^2 = e1 + e2 - 2 r(tau)
    fft_n = 1 << (n + W).bit_length()
    a = np.fft.rfft(x[:W], fft_n)
    b = np.fft.rfft(x, fft_n)
    r = np.fft.irfft(np.conj(a) * b, fft_n)[: TAU_MAX + 1]
    tau = np.arange(TAU_MAX + 1)
    e1 = cs[W] - cs[0]
    e2 = cs[W + tau] - cs[tau]
    d = e1 + e2 - 2 * r
    d[0] = 0.0
    cm = np.ones_like(d)
    csum = np.cumsum(d[1:])
    cm[1:] = d[1:] * tau[1:] / np.maximum(csum, 1e-12)
    return cm


def candidates(cm, max_cands=4):
    """Minimos locales de la CMNDF -> [(f0_hz, cmndf)], ordenados por cmndf."""
    out = []
    for t in range(TAU_MIN + 1, TAU_MAX):
        if cm[t] < CAND_CMNDF and cm[t] <= cm[t - 1] and cm[t] < cm[t + 1]:
            a, b, c = cm[t - 1], cm[t], cm[t + 1]
            den = a - 2 * b + c
            off = 0.5 * (a - c) / den if abs(den) > 1e-12 else 0.0
            out.append((SR / (t + off), float(b)))
    out.sort(key=lambda p: p[1])
    return out[:max_cands]


def f0_track(x, lo_hz=60.0, hi_hz=450.0):
    """F0 por frame de 10 ms; 0 = sin voz. Viterbi sobre candidatos YIN con coste de salto."""
    n = (len(x) - (W + TAU_MAX)) // HOP + 1
    if n <= 0:
        return np.zeros(0), np.zeros(0)
    rms = np.array([np.sqrt(np.mean(x[i * HOP:i * HOP + 400] ** 2)) for i in range(n)])
    gate = max(rms.max() * 0.03, 1e-4)
    cands = []
    for i in range(n):
        if rms[i] < gate:
            cands.append([])
            continue
        c = [(f, v) for f, v in candidates(cmndf(x[i * HOP:])) if lo_hz <= f <= hi_hz]
        cands.append(c)
    # primera pasada: mediana de candidatos fiables -> rango del hablante
    sure = [c[0][0] for c in cands if c and c[0][1] < 0.12]
    if len(sure) >= 10:
        med = float(np.median(sure))
        lo, hi = med / 1.8, med * 1.8
        cands = [[(f, v) for f, v in c if lo <= f <= hi] for c in cands]
    f0 = np.zeros(n)
    conf = np.ones(n)
    # Viterbi sobre tramos con candidatos consecutivos
    i = 0
    while i < n:
        if not cands[i]:
            i += 1
            continue
        j = i
        while j < n and cands[j]:
            j += 1
        seg = cands[i:j]
        cost = [np.array([v for _, v in seg[0]])]
        back = []
        for k in range(1, len(seg)):
            cur = []
            bp = []
            for f, v in seg[k]:
                tr = [cost[-1][m] + JUMP_COST * abs(12 * np.log2(f / pf)) for m, (pf, _) in enumerate(seg[k - 1])]
                m = int(np.argmin(tr))
                cur.append(tr[m] + v)
                bp.append(m)
            cost.append(np.array(cur))
            back.append(bp)
        m = int(np.argmin(cost[-1]))
        path = [m]
        for bp in reversed(back):
            m = bp[m]
            path.append(m)
        path.reverse()
        for k, m in enumerate(path):
            f0[i + k], conf[i + k] = seg[k][m]
        i = j
    f0[conf > VOICED_CMNDF] = 0.0
    return f0, conf


def clean_track(f0):
    """Quita saltos > MAX_JUMP_ST respecto a la mediana movil y elimina islas cortas; mediana de 5."""
    f = f0.copy()
    v = np.nonzero(f)[0]
    if len(v) < 5:
        return f
    st = np.zeros_like(f)
    st[v] = 12 * np.log2(f[v])
    for i in v:
        nb = [st[k] for k in range(max(0, i - 8), min(len(f), i + 9)) if f[k] > 0 and k != i]
        if len(nb) >= 3 and abs(st[i] - np.median(nb)) > MAX_JUMP_ST:
            f[i] = 0.0
    # islas < 4 frames
    i = 0
    while i < len(f):
        if f[i] > 0:
            j = i
            while j < len(f) and f[j] > 0:
                j += 1
            if j - i < 4:
                f[i:j] = 0.0
            i = j
        else:
            i += 1
    # mediana de 5 sobre voz
    g = f.copy()
    for i in np.nonzero(f)[0]:
        w = [f[k] for k in range(max(0, i - 2), min(len(f), i + 3)) if f[k] > 0]
        g[i] = np.median(w)
    return g


TRIM = 2        # frames finales que se descartan (voz creaky)
FINAL = 25      # region final: 250 ms de voz
PRE = 25        # tramo previo: 250 ms de voz
MAX_SPAN = 80   # la region final no abarca mas de 800 ms de reloj


def features(f0):
    """Rasgos en semitonos relativos a la mediana de la propia locucion."""
    v = np.nonzero(f0)[0]
    out = {"voiced_ms": int(len(v) * 10), "rise_st": None, "slope_st_s": None, "excursion_st": None, "end_vs_med_st": None}
    if len(v) < 30:
        return out
    st = 12 * np.log2(f0[v] / np.median(f0[v]))
    st, t = st[:-TRIM], v[:-TRIM] * 0.01
    keep = t >= t[-1] - MAX_SPAN * 0.01
    fin, fin_t = st[keep][-FINAL:], t[keep][-FINAL:]
    if len(fin) < 12:
        return out
    pre = st[: len(st) - len(fin)][-PRE:]
    tail = float(np.median(fin[-8:]))
    out["end_vs_med_st"] = round(tail, 2)
    out["rise_st"] = round(float(tail - np.median(pre)), 2) if len(pre) >= 8 else None
    out["slope_st_s"] = round(float(np.polyfit(fin_t - fin_t[0], fin, 1)[0]), 2)
    out["excursion_st"] = round(float(fin.max() - fin.min()), 2)
    return out


def analyse(path, end_s=None):
    x = read_wav(path)
    if end_s is not None:
        x = x[: int(end_s * SR)]
    f0, _ = f0_track(x)
    f0 = clean_track(f0)
    return features(f0), f0


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--audio-dir", default=str(Path(os.environ["LOCALAPPDATA"]) / "dictum-eval" / "audio"))
    ap.add_argument("--json", help="guarda rasgos por archivo")
    a = ap.parse_args()
    res = {}
    for p in sorted(Path(a.audio_dir).glob("*.wav")):
        ft, _ = analyse(p)
        res[p.stem] = ft
        print(p.stem, ft)
    if a.json:
        Path(a.json).write_text(json.dumps(res, indent=1), encoding="utf-8")
