# Dictum Local

[Español](README.md) · **English**

Dictum Local is a Windows voice dictation app with a Spanish and English Prisma interface. Speech recognition and vocabulary corrections run on your computer. Dictum Local requires no account or API keys and has no telemetry or sync. The app uses the network for optional catalogue downloads. Ollama checks and optional cleanup use `127.0.0.1:11434`. See the [privacy policy](PRIVACY.md).

Download the x64 installer for Windows 10 or 11 with WebView2 from [Releases](https://github.com/homew0rk79/dictum-local/releases). Check the release notes for the features included in that installer. To use Prisma before it is released, follow the [Windows build instructions](README.md#compilar-en-windows).

1. Open **Dictum Local**, choose a microphone, select a local speech model and finish the trial dictation. Press **Ctrl + Shift + Space** to start or stop recording.
2. In **Models**, download a catalogue model or use **Import model** with the original file or an extracted model folder on a local drive. To transcribe as you speak, install **Nemotron 3.5 Live** and enable **Live mode** under **Settings**.
3. In **Vocabulary**, enter the spelling you want and the **Sounds like** variants your model produces. Fixed replacements apply to the final transcript.

## Vocabulary

Enable **Decide from context** for a variant that also has an ordinary use. For example, add `Claude` with the variant `cloud` and the meaning “AI assistant.” Ollama uses the whole sentence during polish. If polish is off, unavailable, or rejected, the transcribed variant is kept. You can keep a separate fixed entry for `cloud code` → `Claude Code`. **Test** applies fixed replacements and flags variants that need context.

For optional cleanup, [set up Ollama in local-only mode](README.md#pulido-opcional-con-ollama). With default settings, enabling cleanup inserts text after you stop recording. Updates from earlier builds preserve completed setup and vocabulary. If the selected local model is missing, install it or select another in **Models**.

Based on [Vkandil/dictum](https://github.com/Vkandil/dictum) under the [MIT license](LICENSE). See the [native library notices](docs/licenses/README.md).
