<p align="center">
  <img src="assets/icon.png" width="112" alt="Lumen logo" />
</p>

<h1 align="center">Lumen</h1>

<p align="center">
  Современный терминал с вкладками для Windows на <b>Rust</b> (<code>eframe</code> / <code>egui</code> + ConPTY + <code>vt100</code>)
</p>

<p align="center">
  <a href="https://github.com/Parashochek/Lumen/releases/latest">
    <img src="https://img.shields.io/badge/Скачать-Releases%20v0.1.0-cba6f7?style=for-the-badge&logo=windows&logoColor=white" alt="Download latest release" />
  </a>
  <img src="https://img.shields.io/badge/Rust-1.101+-89b4fa?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-a6e3a1?style=for-the-badge" alt="Windows" />
</p>

---

## Быстрая установка (1 клик)

1. Перейдите в **[Releases → последняя версия](https://github.com/Parashochek/Lumen/releases/latest)**.
2. Скачайте **`lumen.exe`** (автономный файл ~5 МБ, ничего дополнительно ставить не нужно) **или** архив **`Lumen-v0.1.0-windows-x64.zip`** (с удобными скриптами интеграции в Windows).
3. Запустите `lumen.exe`.
4. *(По желанию)* Запустите `install-integration.ps1` — добавит ярлыки на рабочий стол и в «Пуск», команду `Win+R → lumen` и пункт **«Открыть в Lumen»** в меню Проводника.

---

## Скриншоты

<p align="center">
  <img src="docs/banner.png" alt="Lumen стартовый экран с информацией о железе" width="820" />
</p>

<p align="center">
  <img src="docs/greeting-2.png" alt="Lumen случайное приветствие при каждом запуске" width="820" />
</p>

---

## Возможности
- **Вкладки и оболочки**: создание (`Ctrl+Shift+T` / `+`), выбор оболочки (`▾`: Windows PowerShell, PowerShell 7, `cmd.exe`, Git Bash, WSL), закрытие (`Ctrl+Shift+W` / `×` / средний клик), переключение (`Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+1..9`).
- **Умные названия вкладок**: короткие имена проектов (`Lumen`, `Рабочий стол`, `Загрузки` и т.д.), автообновление при `cd` и `/resume`, переименование двойным кликом или через **правый клик → «Переименовать»**.
- **5 тем оформления**: Catppuccin Mocha (по умолчанию), Tokyo Night, Dracula, One Dark Pro, Nord.
- **Стартовый баннер в стиле neofetch**: truecolor ASCII-арт логотипа Lumen, 8 случайных смешных приветствий, реальные данные о железе (OS, материнская плата, CPU, GPU + VRAM, дисплей, ОЗУ, диски с цветными шкалами, uptime) и векторные рамки без разрывов.
- **Картинки и файлы**:
  - Drag & Drop файлов и картинок прямо в окно (с подсветкой и автокавычками).
  - `Ctrl+V` / `Ctrl+Shift+V` / правый клик → «Вставить»: поддерживает текст, `FileDrop` / `CF_HDROP` (например, скриншоты `Win+Shift+S`) и сырые изображения (сохраняет PNG в `%TEMP%` и вставляет путь). Работает и на EN, и на RU раскладке.
- **Ссылки**: `Ctrl+Click` или правый клик → «Открыть ссылку в браузере» (через `explorer.exe`).
- **Прокрутка**: колесо мыши (включая `Event::MouseWheel` и SGR/X10 события для TUI/CLI-программ), перетаскиваемый скроллбар справа, `Shift+PgUp` / `Shift+PgDn`.
- **Прямой запуск файлов**: `lumen.exe script.bat` / `.cmd` / `.ps1` / `.py` / `.exe` открывает файл в отдельной вкладке и не закрывает её после завершения.
- **Интеграция в Windows**: `install-integration.ps1` / `uninstall-integration.ps1`.

---

## Горячие клавиши
| Комбинация | Действие |
|---|---|
| `Ctrl+Shift+T` | Новая вкладка |
| `Ctrl+Shift+W` | Закрыть вкладку |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Следующая / предыдущая вкладка |
| `Ctrl+1..9` | Переключиться на вкладку 1–9 |
| `Ctrl+Shift+C` / `Ctrl+C` (с выделением) | Копировать |
| `Ctrl+V` / `Ctrl+Shift+V` / `Shift+Ins` | Вставить текст, файл или картинку |
| `Ctrl+Shift+K` | Очистить экран и историю |
| `Shift+PgUp` / `Shift+PgDn` | Прокрутка истории |
| `Ctrl +` / `Ctrl -` / `Ctrl 0` | Масштаб шрифта |
| `F11` | Развернуть / восстановить окно |

---

## Сборка из исходников

```powershell
.\build.ps1
```

Готовый автономный бинарник появится в `target\release\lumen.exe`.
