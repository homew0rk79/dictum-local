# Publish Dictum Local for Windows

1. Match the version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`. Push the versioned source and confirm Windows CI passes.
2. Run **Actions → Windows Release** for that commit. The workflow builds an NSIS x64 installer, installs it silently on the runner, and checks the application, native libraries, and original license.
3. Download the `dictum-local-windows-x64` artifact. Compare the installer SHA-256 with `SHA256SUMS.txt` and exercise the [Windows checklist](windows-release-checklist.md).
4. Create a GitHub release using a tag for the built commit. Upload the installer and checksum. State that the installer is unsigned and document completed and pending acceptance checks.
5. Verify the public download and checksum. The app uses [GitHub Releases](https://github.com/homew0rk79/dictum-local/releases) for manual updates.
