# Fetches the ffmpeg build that game clipping uses and installs ffmpeg.exe and
# ffprobe.exe into dist/ffmpeg next to synapsis.exe. Run from the project root:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\get-ffmpeg.ps1
$ErrorActionPreference = "Stop"
$url = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip"
$tmp = Join-Path $env:TEMP "synapsis-ffmpeg-download"
$zip = Join-Path $env:TEMP "synapsis-ffmpeg.zip"
Write-Host "Downloading $url"
Invoke-WebRequest -Uri $url -OutFile $zip
if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force }
Expand-Archive -Path $zip -DestinationPath $tmp -Force
$bin = Get-ChildItem -Path $tmp -Recurse -Filter ffmpeg.exe | Select-Object -First 1
if (-not $bin) { throw "ffmpeg.exe not found in the downloaded archive" }
$dst = Join-Path (Get-Location) "dist\ffmpeg"
New-Item -ItemType Directory -Path $dst -Force | Out-Null
Copy-Item $bin.FullName (Join-Path $dst "ffmpeg.exe") -Force
$probe = Get-ChildItem -Path $tmp -Recurse -Filter ffprobe.exe | Select-Object -First 1
if ($probe) { Copy-Item $probe.FullName (Join-Path $dst "ffprobe.exe") -Force }
Remove-Item $zip -Force -ErrorAction SilentlyContinue
Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "Installed ffmpeg.exe and ffprobe.exe to $dst"
