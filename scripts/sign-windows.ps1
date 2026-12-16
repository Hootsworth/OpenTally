param(
  [Parameter(Mandatory = $true)]
  [string]$Path
)

$certificatePath = $env:WINDOWS_CERTIFICATE_PATH
if ([string]::IsNullOrWhiteSpace($certificatePath)) {
  Write-Host "No Windows signing certificate configured; leaving beta artifact unsigned."
  exit 0
}

if (-not (Test-Path -LiteralPath $certificatePath)) {
  throw "WINDOWS_CERTIFICATE_PATH does not point to an available PFX file."
}
if ([string]::IsNullOrWhiteSpace($env:WINDOWS_CERTIFICATE_PASSWORD)) {
  throw "WINDOWS_CERTIFICATE_PASSWORD is required when WINDOWS_CERTIFICATE is configured."
}

$signTool = Get-Command signtool.exe -ErrorAction SilentlyContinue
if ($null -eq $signTool) {
  throw "signtool.exe is unavailable on this runner."
}

$timestampUrl = $env:WINDOWS_SIGNING_TIMESTAMP_URL
if ([string]::IsNullOrWhiteSpace($timestampUrl)) {
  $timestampUrl = 'http://timestamp.digicert.com'
}

$arguments = @(
  'sign', '/fd', 'SHA256', '/f', $certificatePath,
  '/p', $env:WINDOWS_CERTIFICATE_PASSWORD,
  '/tr', $timestampUrl,
  '/td', 'SHA256', $Path
)
& $signTool.Source @arguments
if ($LASTEXITCODE -ne 0) {
  throw "Authenticode signing failed for '$Path' (exit code $LASTEXITCODE)."
}
