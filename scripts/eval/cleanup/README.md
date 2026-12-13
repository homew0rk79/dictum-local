# Evaluación de la limpieza local en vivo

Compara la limpieza original (**A**), la validación todo-o-nada por dictado (**N**) y la validación por
oración con rescate (**S**, la actual) usando el modelo local de Ollama
(`qwen3:4b-instruct-2507-q4_K_M`). Solo textos sintéticos (`cases.json`); nada de historial real.

- `polish_bench.py`: port fiel a Python de `src-tauri/src/format.rs` (prompt + validator + signos
  deterministas + unidades de oración `raw_units`/`polish_new`/`finalize_without_model`). Si cambias `format.rs`, actualiza este archivo.
- `selftest.py`: comprueba el port contra los casos de los tests de Rust (sin red).
- `run_eval.py`: ejecuta N y S (por defecto) sobre `cases.json` y escribe `results_<variante>.json` y `summary.json`.
  N pega el raw puro si el validator rechaza; S valida por oración y nunca pega el raw sin signos.
- `cases.json`: casos con `check` (statement, direct_q, indirect, prosody, same_words, tambien_*, exact, plain,
  punctuated = dictados multi-segmento estilo Nemotron; M1 es el caso real que motivó la validación por oración).

## Cómo repetirlo

```powershell
# Ollama debe estar solo en local: GET http://127.0.0.1:11434/api/status -> cloud.disabled == true
$env:PYTHONIOENCODING = "utf-8"
python scripts/eval/cleanup/selftest.py     # debe terminar con "failed: []"
python scripts/eval/cleanup/run_eval.py     # imprime la tabla A vs N
```

`run_eval.py` aborta si Ollama no reporta `cloud.disabled` o si falta el modelo. No reinicia nada.
Para una sola variante: `python run_eval.py --variants=S`. `unidades_rechazadas` = unidades rechazadas / unidades
totales (en A y N, un dictado rechazado cuenta todas sus unidades).

## Reglas que mide

Las preguntas no las decide el modelo: solo la prosodia (el raw ya trae `¿…?`) o un interrogativo
con tilde al inicio de la oración (qué, cómo, cuándo, dónde, quién, cuál, cuánto, «por qué»…).
Una afirmación sin `?` en el raw nunca recibe `¿?`; las preguntas indirectas tampoco.
