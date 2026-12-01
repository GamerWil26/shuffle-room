# Windows PowerShell 5.1+; installed tools are scoped to the current user.
[CmdletBinding()]
param([switch]$YouTube)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$base = Join-Path $env:LOCALAPPDATA 'ShuffleRoom\tools-0.1.1'
$manifest = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'windows-tools.json') | ConvertFrom-Json
# Place temporary files on the target volume so each complete tool can be renamed into place.
$work = Join-Path $base ('.setup-' + [Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Force -Path $base,$work | Out-Null
function Get-VerifiedTool($entry) {
    $file = Join-Path $work $entry.name
    Write-Host "Downloading $($entry.name)"
    Invoke-WebRequest -UseBasicParsing -Uri $entry.url -OutFile $file
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash -ne $entry.sha256) {
        throw "Download failed its checksum: $($entry.name). Run setup again."
    }
    return $file
}
function Install-Tool($name, $entry, $executable) {
    $target = Join-Path $base $name
    $installed = Join-Path $target $executable
    if ((Test-Path -LiteralPath $installed) -and (($name -ne 'ffmpeg') -or (Test-Path (Join-Path $target 'ffprobe.exe')))) { return }
    $file = Get-VerifiedTool $entry
    $unpacked = Join-Path $work $name
    New-Item -ItemType Directory -Path $unpacked | Out-Null
    switch ([IO.Path]::GetExtension($file)) {
        '.7z' {
            $extractor = Get-VerifiedTool $manifest.extractor
            & $extractor x -y "-o$unpacked" $file | Out-Null
            if ($LASTEXITCODE -ne 0) { throw 'Cannot unpack mpv.' }
        }
        '.zip' { Expand-Archive -LiteralPath $file -DestinationPath $unpacked }
        '.exe' { Copy-Item -LiteralPath $file -Destination (Join-Path $unpacked $executable) }
        default { throw 'Unknown playback tool archive.' }
    }
    $binary = Get-ChildItem -LiteralPath $unpacked -Filter $executable -File -Recurse | Select-Object -First 1
    if (!$binary) { throw "Archive is missing $executable" }
    if ($name -eq 'ffmpeg' -and !(Test-Path -LiteralPath (Join-Path $binary.DirectoryName 'ffprobe.exe'))) {
        throw 'The FFmpeg archive is missing ffprobe.exe.'
    }
    try {
        [IO.Directory]::Move($binary.DirectoryName, $target)
    } catch {
        # Concurrent launches can complete the same verified installation.
        if (!(Test-Path -LiteralPath $installed) -or ($name -eq 'ffmpeg' -and !(Test-Path -LiteralPath (Join-Path $target 'ffprobe.exe')))) {
            throw "Cannot install $name at $target. Move an incomplete tool directory aside and retry. $_"
        }
    }
}
try {
    if ($YouTube) {
        Install-Tool 'yt-dlp' $manifest.'yt-dlp' 'yt-dlp.exe'
        Install-Tool 'deno' $manifest.deno 'deno.exe'
    } else {
        Install-Tool 'mpv' $manifest.'mpv-winbuild-cmake' 'mpv.exe'
        Install-Tool 'ffmpeg' $manifest.codexffmpeg 'ffmpeg.exe'
    }
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
