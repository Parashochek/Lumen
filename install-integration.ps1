# Integrates Lumen into Windows for the current user (no admin required)
$ErrorActionPreference = "Stop"

$exe = Join-Path $PSScriptRoot "target\release\lumen.exe"
if (-not (Test-Path $exe)) {
    throw "Не найден $exe — сначала соберите проект через build.ps1"
}

# Remove old LumenTerm integration if present
$oldDesktop = Join-Path ([Environment]::GetFolderPath("Desktop")) "LumenTerm.lnk"
$oldStart = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\LumenTerm.lnk"
Remove-Item -Path $oldDesktop, $oldStart -Force -ErrorAction SilentlyContinue
@(
    "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\lumenterm.exe",
    "HKCU:\Software\Classes\Directory\Background\shell\LumenTerm",
    "HKCU:\Software\Classes\Directory\shell\LumenTerm",
    "HKCU:\Software\Classes\Drive\shell\LumenTerm"
) | ForEach-Object {
    if (Test-Path $_) { Remove-Item -Path $_ -Recurse -Force -ErrorAction SilentlyContinue }
}

$wsh = New-Object -ComObject WScript.Shell

# 1. Desktop shortcut
$desktopLnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "Lumen.lnk"
$sc = $wsh.CreateShortcut($desktopLnk)
$sc.TargetPath = $exe
$sc.WorkingDirectory = $env:USERPROFILE
$sc.Description = "Lumen — современный терминал с вкладками (PowerShell по умолчанию)"
$sc.IconLocation = "$exe,0"
$sc.Save()

# 2. Start Menu shortcut
$startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$startLnk = Join-Path $startMenuDir "Lumen.lnk"
$sc2 = $wsh.CreateShortcut($startLnk)
$sc2.TargetPath = $exe
$sc2.WorkingDirectory = $env:USERPROFILE
$sc2.Description = "Lumen — современный терминал с вкладками (PowerShell по умолчанию)"
$sc2.IconLocation = "$exe,0"
$sc2.Save()

# 3. Win+R App Paths alias ("lumen")
$appPathKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\lumen.exe"
New-Item -Path $appPathKey -Force | Out-Null
Set-ItemProperty -Path $appPathKey -Name "(Default)" -Value $exe
Set-ItemProperty -Path $appPathKey -Name "Path" -Value (Split-Path $exe)

# 4. Explorer context menu: "Открыть в Lumen"
$menuEntries = @(
    @{ Path = "HKCU:\Software\Classes\Directory\Background\shell\Lumen"; Arg = "%V" },
    @{ Path = "HKCU:\Software\Classes\Directory\shell\Lumen"; Arg = "%1" },
    @{ Path = "HKCU:\Software\Classes\Drive\shell\Lumen"; Arg = "%1" }
)
foreach ($entry in $menuEntries) {
    $k = $entry.Path
    New-Item -Path "$k\command" -Force | Out-Null
    Set-ItemProperty -Path $k -Name "(Default)" -Value "Открыть в Lumen"
    Set-ItemProperty -Path $k -Name "Icon" -Value "$exe,0"
    Set-ItemProperty -Path "$k\command" -Name "(Default)" -Value "`"$exe`" --cwd `"$($entry.Arg)`""
}

Write-Host "Готово! Интеграция выполнена:" -ForegroundColor Green
Write-Host "  • Ярлык на рабочем столе: $desktopLnk"
Write-Host "  • Ярлык в меню «Пуск»:   $startLnk"
Write-Host "  • Запуск через Win+R:     lumen"
Write-Host "  • Меню Проводника:        «Открыть в Lumen» (папки, фон папки, диски)"
