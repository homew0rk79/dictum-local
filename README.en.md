# Dictum Local

[Español](README.md) · **English**

Offline voice dictation for Windows, built for people who **speak Spanish and mix in English technical terms**: *pull request*, *merge*, *deploy*, *webhook*. Press a shortcut, speak, and Dictum Local types polished text wherever your cursor is. Speech recognition and correction both run on your computer: no account, no subscription, no audio leaves the machine.

[Download the Windows installer](https://github.com/homew0rk79/dictum-local/releases/latest)

## How it works

Every dictation goes through three steps:

| Step | What happens | Runs on |
|------|--------------|---------|
| 1. **Listen** | Records while the shortcut is active. | Your microphone |
| 2. **Transcribe** | A local speech model turns the audio into text. | Your CPU (or GPU) |
| 3. **Correct in context** | A local language model reads each sentence and fixes what the speech model got wrong. | [Ollama](https://ollama.com), on your computer |

The correction step is what makes mixed-language dictation usable. Speech models often hear similar-sounding words. The corrector uses the surrounding sentence to pick the right one:

| You said | Speech model heard | After correction |
|----------|--------------------|------------------|
| No suena **tan bien** como antes | No suena también como antes | No suena **tan bien** como antes. |
| Revisa el **pull request** | Revisa el circull request | Revisa el **pull request**. |
| Dime cómo configuro el **webhook** | Dime cómo configuro el whook | Dime cómo configuro el **webhook**. |
| **¿**Ya terminaste el refactor**?** *(rising voice)* | Ya terminaste el refactor | **¿**Ya terminaste el refactor**?** |

### Guardrails: it corrects, it does not rewrite

A language model left alone tends to answer questions, paraphrase or invent text. Dictum Local checks every sentence the model returns. It accepts a sentence only when the changes are small and plausible: punctuation, capitals, accents, and at most two words per sentence that **sound like** what was transcribed. Any sentence that fails the check keeps the original transcription, with capitals and punctuation added. You always get what you said, never what the model imagined.

### Questions from your intonation

Spanish questions often differ from statements only by tone: «Ya terminaste el refactor» versus «¿Ya terminaste el refactor?». Dictum Local measures the pitch at the end of each sentence and adds `¿…?` when your voice clearly rises. It also adds them for sentences that start with a question word (*qué, cómo, dónde…*). It prefers missing a question to marking a statement as one.

## Quick start (recommended setup)

1. **Install.** From [Releases](https://github.com/homew0rk79/dictum-local/releases/latest), run `Dictum-Local-…-windows-x64-setup.exe`. Requires 64-bit Windows 10 or 11 with WebView2. The installer is not Authenticode-signed, so Windows may show an unknown-publisher warning. The release includes its SHA-256.
2. **Pick the speech model.** In **Settings → Transcription**, choose **Polished**, then **On this computer**, and download **Parakeet v3**.
3. **Install the corrector.** Install [Ollama for Windows](https://docs.ollama.com/windows), turn on its [local-only mode](https://docs.ollama.com/faq#how-do-i-disable-ollamas-cloud-features) and restart it. Then, in PowerShell:

   ```powershell
   ollama pull qwen3:4b-instruct-2507-q4_K_M
   ```

4. **Turn on correction.** Enable **Polish dictation locally** (and **Detect questions from intonation**), then **Save changes**.
5. **Dictate.** Put the cursor in any text field, press **Ctrl + Shift + Space**, speak, and press it again to finish. **Esc** cancels.

Try: «Revisa el pull request antes de hacer merge a main. ¿Lo revisas hoy?»

## Choosing a speech model

| Model | Mode | Best for | Trade-off |
|-------|------|----------|-----------|
| **Parakeet v3** (recommended) | Polished | Everyday dictation: accurate and fast on any CPU | Text appears when you stop |
| **Nemotron 3.5 Live** | Live | Seeing words appear while you speak | Less accurate on short phrases and mixed-language terms |
| **Whisper Turbo (compact)** | Polished | Highest accuracy | Slow without a fast GPU |

Measured on 36 recordings of one Spanish speaker with English terms, before correction:

| Model | Word error rate | Recognition time per phrase |
|-------|-----------------|-----------------------------|
| Nemotron 3.5 Live | 31.7% | ~0.6 s |
| Parakeet v3 | 24.0% | ~0.2 s |
| Whisper Turbo (compact), AMD GPU via Vulkan | 11.2% | ~5–8 s |

The local correction adds about 1–2 seconds on a mid-range GPU. Small sample, single speaker: treat these as a guide, not a benchmark.

## Features

- **Fully local:** speech models and the corrector run offline after download. Optional cloud providers from the original Dictum remain available; read the [privacy policy](PRIVACY.md) before enabling any.
- **Mixed Spanish and English:** keeps technical terms as you say them.
- **Context correction** per sentence, with guardrails against rewriting.
- **Intonation-based question marks** for Spanish yes/no questions.
- **Live or Polished:** type as you speak, or insert the final text when you stop.
- **Works in any app:** inserts at the cursor, with a small on-screen indicator while recording and correcting.
- **Model preloading:** the selected local model loads at startup, so the first dictation is as fast as the rest.
- **Private by default:** no telemetry, raw audio is never stored, and history is optional and stays on your computer.

## Limits

- Corrections are deliberately small: at most two words per sentence. A badly misrecognized phrase stays as transcribed. That's a speech-model problem, so try a more accurate model.
- Intonation detection needs a clear rise at the end. Questions said with a flat tone may get no `¿?`.
- Correction handles dictations up to 6,000 UTF-8 bytes. Longer text is kept as transcribed.

## Development

On Windows x64, install Node.js 22, stable Rust, the Visual Studio C++ build tools, LLVM and CMake. See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/#windows) and the [local models guide](docs/local-models.md).

```powershell
npm ci
npm test
npm run desktop:dev
```

- **Evaluation tools** live in [`scripts/eval`](scripts/eval/README.md): a correction benchmark against the local Ollama model, and a speech benchmark on your own recordings. Recordings and reports stay outside the repository.
- **GPU builds:** Whisper can use the GPU with `--features vulkan` (requires the Vulkan SDK). On AMD cards the bundled whisper.cpp runs Vulkan slowly, so Parakeet on the CPU is usually faster.
- **Releases:** the **Windows Release** workflow builds an NSIS installer and its SHA-256 file.

Based on [Dictum](https://github.com/Vkandil/dictum) (MIT).
