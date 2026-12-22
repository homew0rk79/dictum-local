# Privacy policy

Updated 22 December 2026 for the Prisma version on `main`. Check the release notes for the features in your installed version.

Dictum Local is a Windows desktop application derived from [Dictum](https://github.com/Vkandil/dictum). It transcribes and corrects dictation on your computer without cloud speech recognition, accounts, API keys, telemetry or sync.

## Audio and text

Dictum Local processes microphone audio in memory during dictation. It does not save raw microphone recordings to disk. The CLI reads the WAV files you explicitly supply.

The app keeps the most recent dictation, including raw and final text, in memory for the Home screen until the app exits or a new result replaces it. It can type or paste into the active application. The destination application and Windows clipboard settings govern what happens to text they receive.

## Network access

- Optional voice model downloads contact the hosts listed in the [model catalogue](src-tauri/catalog/local-models.json), currently GitHub and Hugging Face, and their delivery infrastructure. Requests contain no audio, transcripts or vocabulary.
- Dictum Local checks Ollama and, when cleanup is enabled, sends the corrected transcript and vocabulary terms used by the prompt to `http://127.0.0.1:11434`. It checks that Ollama reports cloud features disabled and that the selected model is installed locally before sending the transcript. Audio stays in Dictum Local.
- You download releases manually from GitHub. External links open in the browser. Installing Ollama and fetching its cleanup model are separate actions you perform outside Dictum Local.

## Local storage

Settings and vocabulary, including variants and notes, are stored in a local SQLite database that Dictum Local does not encrypt. Model files are kept on disk. When upgrading, the app leaves any existing history and snippet tables and former provider files intact. The current app does not use those tables or files. Uninstalling the app can leave user data on disk.

## Contact

For privacy questions, contact the maintainer through the [project repository](https://github.com/homew0rk79/dictum-local/issues). Keep recordings, transcripts and credentials out of public issues. See [SECURITY.md](SECURITY.md) for private vulnerability reporting.
