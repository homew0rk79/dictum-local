# Evaluación de entonación de preguntas (ASR local)

Mide si el reconocedor streaming local (Nemotron vía sherpa-onnx) captura la
**entonación de pregunta** en español, usando TUS grabaciones. Todo está en
`scripts/eval/asr/`. El audio y los informes viven FUERA del repo, en
`%LOCALAPPDATA%\dictum-eval\` (y `*.wav` / informes están en `.gitignore`).

## 1. Grabar

```powershell
cd scripts\eval\asr
.\record.ps1                       # 29 frases x 2 tomas
.\record.ps1 -Takes 3 -Only p01,p02,p13
.\record.ps1 -OutDir D:\otra\carpeta
```

- Formato: WAV 16 kHz, mono, 16 bit; nombre `<id>_t<toma>.wav`.
- Pulsa Enter, espera ~1 s, habla, calla ~1 s y pulsa Enter.
- Las preguntas, con entonación natural. NO leas los signos en voz alta.
- Las afirmaciones del par (mismas palabras sin signos) con tono final descendente.
- Frases en `phrases.json`: pares sí/no (p01-p12), wh (p13-p16), indirectas
  (p17-p20), mixtas, tag, trampas de subida continuativa, exclamativa y homófonos.

## 2. Compilar el CLI nuevo (lo ejecutas tú)

```powershell
cd src-tauri
cargo build --release --bin dictum-cli
```

Queda en `src-tauri\target\release\dictum-cli.exe`.

## 3. Evaluar antes / después

`run_eval.py` usa por defecto el CLI nuevo si existe; si no, el instalado
(`%LOCALAPPDATA%\dictum\dictum-cli.exe`, v1.4.0).

```powershell
# ANTES: CLI instalado (sin los cambios)
python -I -X utf8 run_eval.py --cli "$env:LOCALAPPDATA\dictum\dictum-cli.exe" --language auto,es --label antes
# DESPUÉS: CLI recién compilado
python -I -X utf8 run_eval.py --cli ..\..\..\src-tauri\target\release\dictum-cli.exe --language auto,es --label despues
```

Opciones: `--models` (por defecto `D:\Proyectos\transcriptor-prueba\data\models`),
`--audio-dir`, `--phrases`, `--out`, `--keep-accents`.

El script crea un `DICTUM_DATA_DIR` temporal con una *junction* `models` hacia los
modelos reales y la retira con `rmdir` (nunca borra de forma recursiva a través de ella).
Salida: `report.md` y `results.json` en
`%LOCALAPPDATA%\dictum-eval\reports\<timestamp>\`.

## 4. Cómo leer las métricas

- **WER normalizado**: sin mayúsculas, puntuación ni acentos (`--keep-accents` los distingue).
- **Primera/última palabra perdida**: recorte de inicio/fin (arranque o final del streaming).
- **Pregunta detectada**: la salida contiene `?` o `¿`. Precisión/recall/F1 contra
  `is_question`, global y por categoría.
  - *Pares sí/no*: la métrica clave; solo cambia la entonación. Recall bajo = no la captura.
  - *Falsas preguntas*: afirmaciones, trampas (subida continuativa) o exclamativas marcadas con `?`.
- **Latencia**: por archivo, incluye el arranque del CLI (úsala solo comparativamente).
- **Prosodia F0 (numpy)**: `end_vs_body_st` (mediana del final vs cuerpo, en semitonos),
  `final_slope_st` (pendiente de los últimos ~300 ms), `voiced_ms`.
- **Prosodia del CLI**: líneas de stderr (`voiced_ms`, `end_vs_body_st`, `final_slope_st`,
  `rising`) si el CLI las emite con `DICTUM_LOCAL_TIMINGS=1`; el parseo es tolerante.

## 5. Calibrar DICTUM_PROSODY_RISE_ST / DICTUM_PROSODY_SLOPE_ST

En la sección "Prosodia" del informe, mira los pares sí/no:

- `end_vs_body_st` -> umbral sugerido para `DICTUM_PROSODY_RISE_ST`.
- `final_slope_st` -> umbral sugerido para `DICTUM_PROSODY_SLOPE_ST`.

Usa el "mejor umbral único" (`> X`) con su exactitud; prefiere el de la sección
del CLI si existe (son los números reales del detector). Si las medias de
preguntas y afirmaciones casi coinciden (exactitud ~50%), esa señal no separa y
no debe usarse. Comprueba además que las trampas (p24-p25) no superen el umbral:
si lo hacen, súbelo. Aplica con, por ejemplo,
`$env:DICTUM_PROSODY_RISE_ST = "2.0"` y repite la evaluación.

## Limitaciones

- La voz sintética de Windows (TTS) tiene la misma prosodia en preguntas y
  afirmaciones: sirve solo para probar el arnés, no para medir entonación.
- Con pocas tomas (2 por frase) los umbrales son orientativos.
- El estimador F0 es autocorrelación simple; falla con voz muy susurrada o ruido.
