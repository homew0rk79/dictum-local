# Windows release checklist

## CI and package

- Confirm Windows CI passes on the release commit.
- Confirm the Windows Release workflow installs the NSIS package and finds the executable, native DLLs and license notices.
- Download the release asset and verify its SHA-256. Confirm the release notes describe the publisher signing status.

## Windows desktop

On a clean Windows 10 or 11 x64 profile:

1. Install the package and open **Dictum Local** from Start. Set up Whisper Base and test the microphone.
2. Test the global shortcut in Notepad, a browser field, and a code editor. Check **Esc**, accented text, and pasting at the cursor.
3. Enable **Live** with Nemotron and local cleanup with Ollama. Dictate a phrase mixing Spanish and English and a longer dictation. Check that the indicator stays visible during polishing and the draft is replaced where the editor permits it.
4. Close to the tray, pause and resume, then enable **Launch on startup** and verify the app is ready after signing back in.
5. Uninstall and verify the Start menu entry is removed. Record any checks that still need a real microphone or another Windows configuration.
