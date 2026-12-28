# Removes Lumen (and legacy LumenTerm) shortcuts, Win+R alias, and Explorer context menu entries
$ErrorActionPreference = "Continue"

$desktopDir = [Environment]::GetFolderPath("Desktop")
$startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
Remove-Item -Path (Join-Path $desktopDir "Lumen.lnk"), (Join-Path $desktopDir "LumenTerm.lnk"), (Join-Path $startMenuDir "Lumen.lnk"), (Join-Path $startMenuDir "LumenTerm.lnk") -Force -ErrorAction SilentlyContinue

$keys = @(
    "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\lumen.exe",
    "HKCU:\Software\Classes\Directory\Background\shell\Lumen",
    "HKCU:\Software\Classes\Directory\shell\Lumen",
    "HKCU:\Software\Classes\Drive\shell\Lumen",
    "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\lumenterm.exe",
    "HKCU:\Software\Classes\Directory\Background\shell\LumenTerm",
    "HKCU:\Software\Classes\Directory\shell\LumenTerm",
    "HKCU:\Software\Classes\Drive\shell\LumenTerm"
)
foreach ($k in $keys) {
    if (Test-Path $k) {
        Remove-Item -Path $k -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "Интеграция Lumen удалена." -ForegroundColor Yellow
