# Rebuild script for Lumen (uses Rust's self-contained linker + WinLibs dlltool/as)
$ErrorActionPreference = "Stop"

$rustupBin = "$env:USERPROFILE\.cargo\bin"
$selfContainedLinker = "$env:USERPROFILE\.rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\x86_64-w64-mingw32-gcc.exe"

$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $selfContainedLinker
$env:RUSTFLAGS = "-C link-self-contained=yes"

if (Test-Path "C:\mingw64\bin") {
    $env:PATH = "C:\mingw64\bin;$rustupBin;$env:PATH"
} else {
    $env:PATH = "$rustupBin;$env:PATH"
}

& cargo build --release
if ($LASTEXITCODE -eq 0) {
    Write-Host "`nГотово! Бинарник: $PSScriptRoot\target\release\lumen.exe" -ForegroundColor Green
}
