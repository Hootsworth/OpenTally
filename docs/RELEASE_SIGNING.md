# Release Code Signing & Updater Configuration

[`.github/workflows/release.yml`](../.github/workflows/release.yml) supports automated macOS code signing / notarization and Tauri updater signatures when repository secrets are configured, while still producing unsigned beta/RC installers + `SHA256SUMS.txt` when secrets are unset (signing variables are only exported to `GITHUB_ENV` when non-empty so empty secrets never trigger `security import`).

## Optional GitHub Actions Secrets

| Secret | Platform | Purpose |
| :--- | :--- | :--- |
| `APPLE_CERTIFICATE` | macOS | Base64-encoded Developer ID Application `.p12` certificate |
| `APPLE_CERTIFICATE_PASSWORD` | macOS | Password protecting the `.p12` certificate |
| `APPLE_SIGNING_IDENTITY` | macOS | Developer ID signing identity string |
| `APPLE_ID` | macOS | Apple ID email for `notarytool` notarization |
| `APPLE_PASSWORD` | macOS | App-specific password for notarization |
| `APPLE_TEAM_ID` | macOS | Apple Developer Team ID |
| `TAURI_SIGNING_PRIVATE_KEY` | All | Tauri updater private key for signed update manifests |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | All | Password protecting the updater private key |

## Windows Authenticode Signing

For Windows `.msi` and NSIS `.exe` Authenticode signing (EV token or Azure Trusted Signing / SignTool), add a signing certificate step or configure `tauri.conf.json` `bundle.windows.certificateThumbprint` / `signCommand` once an organization code-signing certificate is provisioned prior to `v1.0.0`.

## Checksum Verification (`SHA256SUMS.txt`)

Every release publishes `SHA256SUMS.txt` alongside all installers so operators can verify integrity:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```
