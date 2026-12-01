param([string]$Target = "x86_64-pc-windows-msvc")
$ErrorActionPreference = "Stop"
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    cargo build --release --locked --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Rust build failed" }
    $stage = "dist/shuffle-room-0.1.2-windows-x64"
    if (Test-Path $stage) { throw "The staging directory already exists. Move it aside and retry." }
    New-Item -ItemType Directory -Force "$stage/bin" | Out-Null
    Copy-Item "target/$Target/release/shuffle-room.exe" $stage
    Copy-Item README.md,TESTING.md,LICENSE,THIRD_PARTY.md $stage
    Copy-Item "packaging/Start Shuffle Room.cmd","packaging/Setup-Playback.ps1","packaging/windows-tools.json" $stage
    Copy-Item "packaging/bin-README.txt" "$stage/bin/README.txt"
    python scripts/collect-notices.py --target $Target --out "$stage/third-party-notices"
    if ($LASTEXITCODE -ne 0) { throw "Notice collection failed" }
    Compress-Archive -Path $stage -DestinationPath "$stage.zip" -Force
    Get-FileHash "$stage.zip" -Algorithm SHA256
} finally { Pop-Location }
