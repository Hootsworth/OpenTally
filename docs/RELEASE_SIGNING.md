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
| `WINDOWS_CERTIFICATE` | Windows | Base64-encoded Authenticode `.pfx` certificate |
| `WINDOWS_CERTIFICATE_PASSWORD` | Windows | Password protecting the `.pfx` certificate |
| `WINDOWS_SIGNING_TIMESTAMP_URL` | Windows | Optional RFC 3161 timestamp service URL |

## Windows Authenticode Signing

The release workflow decodes `WINDOWS_CERTIFICATE` only on the runner and uses Tauri's Windows `signCommand` hook to invoke `signtool.exe` with SHA-256 and an RFC 3161 timestamp. When no Windows certificate is configured, beta artifacts remain intentionally unsigned; when a certificate is configured but cannot be used, the build fails rather than publishing an incorrectly represented installer.

## Checksum Verification (`SHA256SUMS.txt`)

Every release publishes `SHA256SUMS.txt` alongside all installers so operators can verify integrity:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```
