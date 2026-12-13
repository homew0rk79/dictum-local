"""Compara variantes de limpieza (A original, N todo-o-nada, S por oración) contra Ollama local (solo loopback).

Uso:  python run_eval.py [cases.json] [directorio_salida] [--variants=N,S]
Escribe results_<variante>.json y summary.json. No imprime ni guarda dictados reales:
los casos son sintéticos (cases.json).
"""
import json, os, statistics, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import polish_bench as pb


def words(text):
    return [w for _, _, w in pb.word_tokens(text)]


def marks(text):
    return "".join(c for c in text if c in "¿?")


def verdict(case, inserted):
    """Devuelve (ok, exacto) o (None, None) si el caso es informativo."""
    kind, raw, expect = case["check"], case["raw"], case["expect"]
    low = inserted.lower()
    if kind == "statement":
        return marks(inserted) == "", None
    if kind == "same_words":
        return marks(inserted) == "" and words(inserted) == words(raw), None
    if kind == "direct_q":
        m = inserted.strip().startswith("¿") and inserted.strip().endswith("?") and inserted.count("¿") == 1
        return m, m and words(inserted) == words(expect)
    if kind == "indirect":
        return marks(inserted) == "" and words(inserted) == words(expect), None
    if kind == "prosody":
        return marks(inserted) == marks(expect), marks(inserted) == marks(expect) and words(inserted) == words(expect)
    if kind == "tambien_degree":
        return "tan bien" in low, None
    if kind == "tambien_add":
        return "también" in low and "tan bien" not in low, None
    if kind == "punctuated":
        sentences = pb.split_sentences(inserted)
        # Al menos una oración por unidad del raw: un dictado pegado sin cortes no cuenta como puntuado.
        ok = len(sentences) >= len(pb.raw_units(raw))
        for k, (start, body_end, term_end) in enumerate(sentences):
            body = inserted[start:body_end].lstrip("¿¡")
            last_word = body.split()[-1] if body.split() else ""
            closed = term_end > body_end or (k == len(sentences) - 1 and pb.protected(last_word))
            ok = ok and bool(body) and not body[0].islower() and closed
        return ok, None
    if kind == "exact":
        return words(inserted) == words(expect), None
    return None, None


def pct(a, b):
    return f"{a}/{b}"


def summarize(rows):
    def sel(*kinds):
        return [r for r in rows if r["check"] in kinds]
    ms = sorted(r["ms"] for r in rows)
    units = sum(r["units_total"] for r in rows)
    rej = units - sum(r["units_polished"] for r in rows)
    none = sum(r["units_polished"] == 0 for r in rows)
    d = sel("direct_q")
    pr = sel("prosody")
    st = sel("statement", "same_words")
    mp = sel("punctuated")
    return {
        "n": len(rows),
        "unidades_rechazadas": f"{rej}/{units} ({rej / units:.0%})",
        "dictados_sin_ningun_pulido": f"{none}/{len(rows)} ({none / len(rows):.0%})",
        "multi_segmento_con_cada_oración_puntuada": pct(sum(bool(r["ok"]) for r in mp), len(mp)),
        "preguntas_directas_con_signos": pct(sum(r["ok"] for r in d), len(d)),
        "preguntas_directas_texto_exacto": pct(sum(bool(r["exact"]) for r in d), len(d)),
        "indirectas_preservadas": pct(sum(r["ok"] for r in sel("indirect")), len(sel("indirect"))),
        "falsos_signos_en_afirmaciones": pct(sum(not r["ok"] for r in sel("statement", "same_words")), len(st)),
        "sin_respuesta_sí_no_sin_prosodia": pct(sum(r["ok"] for r in sel("same_words")), len(sel("same_words"))),
        "prosodia_signos_preservados": pct(sum(r["ok"] for r in pr), len(pr)),
        "prosodia_texto_exacto": pct(sum(bool(r["exact"]) for r in pr), len(pr)),
        "también_grado_recuperado": pct(sum(r["ok"] for r in sel("tambien_degree")), len(sel("tambien_degree"))),
        "también_aditivo_conservado": pct(sum(r["ok"] for r in sel("tambien_add")), len(sel("tambien_add"))),
        "ms_mediana": statistics.median(ms),
        "ms_p90": ms[int(len(ms) * 0.9)],
        "ms_max": ms[-1],
    }


def outcome(variant, raw, out, done_ok):
    """(texto final, unidades totales, unidades pulidas, motivo). A y N pegan el raw puro al rechazar."""
    if variant == "S":
        if not done_ok:
            text, n = pb.finalize_without_model(raw)
            return text, n, 0, "model_error"
        r = pb.polish_new(raw, out)
        return r["text"], r["units_total"], r["units_polished"], r["reason"] or "ok"
    total = max(1, len(pb.raw_units(raw)))
    final, reason = pb.VARIANTS[variant][1](raw, out) if done_ok else (None, "model_error")
    return (final if final is not None else raw), total, (total if final is not None else 0), reason


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    cases_path = args[0] if args else os.path.join(os.path.dirname(os.path.abspath(__file__)), "cases.json")
    out_dir = args[1] if len(args) > 1 else os.path.dirname(os.path.abspath(__file__))
    variants = "N,S"
    for a in sys.argv[1:]:
        if a.startswith("--variants="):
            variants = a.split("=", 1)[1]
    cases = json.load(open(cases_path, encoding="utf-8"))
    pb.check_local_only()
    summary = {}
    for v in variants.split(","):
        pb.chat("hola", v)  # calentamiento (el modelo puede estar residente)
        rows = []
        for c in cases:
            out, ms, done_ok, ev, pe = pb.chat(c["raw"], v)
            inserted, units_total, units_polished, reason = outcome(v, c["raw"], out, done_ok)
            ok, exact = verdict(c, inserted)
            rows.append({"id": c["id"], "cat": c["cat"], "check": c["check"], "raw": c["raw"], "expect": c["expect"],
                         "model_out": out.strip(), "validator": reason, "inserted": inserted,
                         "polished": units_polished > 0, "units_total": units_total, "units_polished": units_polished,
                         "ok": ok, "exact": exact, "ms": round(ms),
                         "eval_tokens": ev, "prompt_tokens": pe})
            print(f'{c["id"]:>4} {v} {round(ms):>5}ms {"OK " if units_polished == units_total else ("PAR" if units_polished else "REJ")} {"✓" if ok else ("·" if ok is None else "✗")}'
                  f' | {inserted} | {reason}', flush=True)
        json.dump(rows, open(os.path.join(out_dir, f"results_{v}.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
        summary[v] = summarize(rows)
    json.dump(summary, open(os.path.join(out_dir, "summary.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    keys = list(next(iter(summary.values())).keys())
    print("\n| métrica | " + " | ".join(summary) + " |\n|---|" + "---|" * len(summary))
    for k in keys:
        print(f"| {k} | " + " | ".join(str(summary[v][k]) for v in summary) + " |")


if __name__ == "__main__":
    main()
