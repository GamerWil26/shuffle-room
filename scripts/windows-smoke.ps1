# Run on a Windows x64 test machine with networking for the initial helper setup.
param([Parameter(Mandatory=$true)][string]$Package)
$ErrorActionPreference = 'Stop'
$work = Join-Path ([IO.Path]::GetTempPath()) ('shuffle-room-smoke-' + [Guid]::NewGuid())
New-Item -Path $work -ItemType Directory | Out-Null
try {
    Expand-Archive -LiteralPath $Package -DestinationPath $work
    $root = (Get-ChildItem -Path $work -Recurse -File -Filter 'Setup-Playback.ps1').DirectoryName
    & (Join-Path $root 'Setup-Playback.ps1')
    & (Join-Path $root 'Setup-Playback.ps1') -YouTube
    $tools = Join-Path $env:LOCALAPPDATA 'ShuffleRoom\tools-0.1.1'
    $ffmpeg = Join-Path $tools 'ffmpeg\ffmpeg.exe'
    $clips = Join-Path $work 'Room clips'
    New-Item -Path $clips -ItemType Directory | Out-Null
    foreach ($spec in @(@('quiet.mp4', '0.15', 'aac'), @('loud.mkv', '5', 'flac'))) {
        & $ffmpeg -nostdin -v error -f lavfi -i 'testsrc2=s=160x90:r=15:d=2' -f lavfi -i "sine=duration=2,volume=$($spec[1])" -c:v libx264 -c:a $spec[2] -shortest (Join-Path $clips $spec[0])
        if ($LASTEXITCODE -ne 0) { throw 'Cannot generate synthetic clip' }
    }
    $log = Join-Path $work 'events.jsonl'
    $player = Join-Path $root 'shuffle-room.exe'
    & $player $clips --headless --log $log --max-clips 4 --timeout 90
    if ($LASTEXITCODE -ne 0) { throw 'Playback failed' }
    $done = @(Get-Content $log | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object kind -eq 'finished')
    if ($done.Length -ne 4 -or $done[0].path -eq $done[1].path -or $done[1].path -eq $done[2].path -or $done[2].path -eq $done[3].path) {
        throw 'Expected two shuffled passes with no adjacent repeats'
    }
    & $player $clips --headless --mpv (Join-Path $work 'missing-mpv.exe') --log $log --timeout 30
    if ($LASTEXITCODE -eq 0 -or !(Select-String -LiteralPath $log -SimpleMatch 'Playback setup required') -or (Select-String -LiteralPath $log -SimpleMatch '"kind":"skipped"')) {
        throw 'Missing mpv should display a setup error without quarantining clips'
    }
    Write-Host 'Packaged playback and missing-helper diagnostics passed.'
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force
}
