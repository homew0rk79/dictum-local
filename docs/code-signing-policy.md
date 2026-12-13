# Windows publisher signing

Dictum Local publishes unsigned Windows NSIS installers. Windows may display an unknown-publisher warning or block the installer under Smart App Control or a managed policy.

The [Windows Release workflow](releasing.md) publishes SHA-256 checksums with the installer. Verify the file before installation:

```powershell
Get-FileHash -Algorithm SHA256 .\Dictum-Local-1.0.0-windows-x64-setup.exe
```

Compare the hash with the release's `SHA256SUMS.txt`. A matching hash verifies the file matches the published asset. Windows publisher identity still depends on Authenticode.
