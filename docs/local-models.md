# Local speech models

Use **Models → Speech models** to download a model, then choose **Use model**. Use **Settings → Live mode** to enable streaming with Nemotron. The Windows installer includes the CPU inference engines. Model weights are installed separately.

| Family | Runtime | Use |
| --- | --- | --- |
| Whisper Tiny, Base and Small | whisper.cpp | Multilingual dictation |
| Whisper Large v3, Turbo and Turbo (compact) | whisper.cpp | Multilingual dictation with larger models |
| Parakeet v3 | sherpa-onnx | Dictation in European languages |
| Qwen3-ASR 0.6B | sherpa-onnx | Multilingual dictation |
| Moonshine Tiny English | sherpa-onnx | Lightweight English dictation |
| Nemotron 3.5 Live | sherpa-onnx | Streaming dictation |

The [catalogue](../src-tauri/catalog/local-models.json) lists model URLs, sizes, SHA-256 hashes, supported languages and licences. Downloads can be paused and resumed. You can remove an installed model from **Models** when it is not in use.

## Import from disk

Open **Models → Import model**, select the corresponding catalogue entry, enter the source path from a local drive, and choose **Verify and import**.

- For an original catalogue file (`.bin` or `.tar.bz2`), Dictum Local verifies the size and SHA-256 before installing it.
- For an extracted ONNX model, enter the folder that directly contains the required files. Dictum Local checks that the expected files exist and have content. The catalogue provides a hash for the archive, with no individual hashes for the extracted files.
- For a Whisper folder, include the original `.bin` with its catalogue filename. Dictum Local verifies that file by size and SHA-256.

Dictum Local copies the imported model into its managed model directory. After installation, choose **Use model**.

## CLI

If you have built the CLI from source, you can download or import a model before opening the desktop setup assistant. Use the same Windows account and data directory for both.

```powershell
dictum-cli.exe models list
dictum-cli.exe models download whisper-small
# Alternatively, import Whisper Small from disk.
# dictum-cli.exe models import whisper-small C:\Models\ggml-small.bin
dictum-cli.exe models import parakeet-v3 C:\Models\parakeet-extracted
dictum-cli.exe transcribe recording.wav --model whisper-small --language es
```

Use 16 kHz mono PCM16 WAV files. The CLI routes Nemotron through its native streaming engine. `DICTUM_DATA_DIR` can select an isolated data directory.

CPU inference is the packaged default. Whisper source builds can opt into the `cuda` or `vulkan` Cargo feature with the corresponding SDK and drivers.
