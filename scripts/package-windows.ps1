# Packages the Windows portable zip.
# Run on Windows x64 after `cargo build --release --manifest-path apps/windows/Cargo.toml`
# and `cargo build --release -p tinytiro-cli`.
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$OutDir = Join-Path $Root "build\windows-portable"
$ZipPath = Join-Path $Root "build\TinyTiro-0.1.0-dev-win-x64.zip"

if (Test-Path $OutDir) { Remove-Item -Recurse -Force $OutDir }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Copy-Item (Join-Path $Root "apps\windows\target\release\tinytiro-windows.exe") $OutDir
Copy-Item (Join-Path $Root "target\release\tinytiro.exe") $OutDir
Copy-Item (Join-Path $Root "LICENSE") $OutDir
Copy-Item (Join-Path $Root "LICENSE-tinyasr") $OutDir
Copy-Item (Join-Path $Root "NOTICE") (Join-Path $OutDir "NOTICE.txt")
Copy-Item (Join-Path $Root "docs\verification-windows.md") (Join-Path $OutDir "CHECKLIST.md")

if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Compress-Archive -Path "$OutDir\*" -DestinationPath $ZipPath
Write-Host "==> Packaged $ZipPath"
