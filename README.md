# 🎮 Discord Game Activity Manager

<p align="center">
  <img src="app_icon.png" width="96" height="96" alt="Discord Game Activity Manager Logo" />
</p>

<p align="center">
  <strong>Мощный десктопный менеджер игровой активности и квестов Discord нового поколения</strong><br>
  <em>A high-performance desktop Discord game activity and quest farming manager written in Rust.</em>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2021_Edition-orange?logo=rust" alt="Rust 2021" />
  <img src="https://img.shields.io/badge/GUI-egui_0.29-blue" alt="egui" />
  <img src="https://img.shields.io/badge/Platform-Windows-0078D6?logo=windows" alt="Platform Windows" />
  <img src="https://img.shields.io/badge/Discord-Local_IPC-5865F2?logo=discord" alt="Discord IPC" />
  <img src="https://img.shields.io/badge/Quests-Play_%26_Video-22C55E?logo=discord" alt="Discord Quests" />
  <img src="https://img.shields.io/badge/Games_Catalog-25%2C000%2B_Verified-success" alt="Catalog" />
  <img src="https://img.shields.io/badge/License-MIT-lightgrey" alt="License" />
</p>

---

[🇷🇺 Русский](#-на-русском) | [🇬🇧 English](#-in-english)

---

## 🇷🇺 На русском

### 🌟 О проекте

**Discord Game Activity Manager** — это легковесное, высокопроизводительное нативное приложение для Windows, предназначенное для:
1. **Прохождения заданий Discord Quests** (орбсы, аватары, рамки, нитро-награды) без необходимости скачивать тяжёлые игры по 50–150 ГБ.
2. **Прокачки значка игровой активности профиля Discord** через автоматическую ротацию игр из верифицированного каталога.

---

### 🚀 Ключевые особенности

- ⚡ **Двухуровневый гибридный движок (100% распознавание в Discord):**
  - **Discord Local IPC (`\\.\pipe\discord-ipc-0`):** Мгновенная прямая передача статуса `SET_ACTIVITY` через локальный сокет Discord с официальным `Client ID` игры. Discord сразу показывает статус *«Играет в ...»* с оригинальной иконкой и таймером.
  - **Process & Window Hooks (Stub Processes):** Для игр с квестами Discord запускаются микро-заглушки процессов с зарегистрированными в каталоге именами исполняемых файлов (`.exe`), перехватываемые сканером Discord.
- 📚 **Каталог из 25 000+ игр Discord с автообновлением при запуске:**
  - База верифицирована и очищена от мусора, иероглифов и спецсимволов.
  - При запуске (и по кнопке `↻`) программа в фоне синхронизируется с официальным `applications/detectable` API Discord и сохраняет локальный кэш `games_db_cache.json`, автоматически добавляя новые игры.
  - Удобный поиск с автоподбором по русским и английским синонимам (`COD`, `GTA`, `Dota`, `Варкрафт`, `Геншин`, `Пет Пленет` и др.), а также избранные игры (`★`) и сортировка (`А–Я`, `Я–А`, `Избранные сверху`, `С .EXE сверху`).
- 🖼️ **Каскадная подгрузка иконок:**
  - Иконки и описания подтягиваются асинхронно из кэша `detectable` (`icon_hash` и `cover_image_hash`), Discord RPC API и Steam-обложек (с обрезкой в квадратный PNG) и кэшируются локально в `icon_cache/`.
- 🛡️ **Защита ПК, системный трей и анти-пауза квестов:**
  - Процессы-заглушки потребляют **0% CPU** и **~1.5 МБ RAM**.
  - **Smart Protection:** программа автоматически сканирует запущенные на ПК процессы и исключает из ротации игры, в которые вы реально играете (CS2, Dota, Steam и т.д.).
  - **Системный трей и Анти-пауза видео:** сворачивание в трей, быстрые действия из меню трея и встроенный патч анти-паузы видео Discord для квестов.
- 🎯 **Вкладка «КВЕСТЫ» (Игры, Видео, Стримы и Активности):**
  - Автоматическая синхронизация квестов вашего аккаунта из `/quests/@me` и промо-плейсментов `/quests/get-decisions` (`Discord`, `PTB`, `Canary`) через расшифровку локальной сессии (`DPAPI + AES-GCM`).
  - Поддержка видео-квестов (`WATCH_VIDEO`, `WATCH_VIDEO_ON_MOBILE`) с естественным темпом **1x в реальном времени** (шаг `8–12 сек` и паузы между квестами), игровых и стрим-квестов (`PLAY_ON_DESKTOP`, `PLAY_ON_DESKTOP_V2`, `PLAY_ACTIVITY`, `STREAM_ON_DESKTOP`), а также отображение прочих платформ (`XBOX`, `PS`, `ACHIEVEMENT`).
  - Принятие квестов (`ПРИНЯТЬ КВЕСТ`), двойной выбор (`▶ ВИДЕО` / `▶ ИГРА`), фильтры (`ВСЕ`, `ДОСТУПНЫЕ`, `ВИДЕО`, `ИГРОВЫЕ`), скрытие выполненных и пакетный запуск **«▶ ПРОЙТИ ВСЕ ВИДЕО»**.
- 🔄 **Бесшовное автообновление (In-Place Swap):**
  - Обновление исполняемого файла «на лету» без блокировок Windows (`ERROR_ACCESS_DENIED`).
  - Установка без всплывающих окон подтверждения UAC.
- 🌍 **Мультиязычность и масштабирование UI:**
  - Интерфейс и меню трея на 3 языках: Русский, Українська, English.
  - 4 масштаба интерфейса (100%, 115%, 130%, 145%) на нативном шрифте Windows Segoe UI.

---

### 🕹️ Режимы работы

#### 1. Вкладка «КАТАЛОГ»
- Позволяет выбрать любую игру из каталога через строку поиска, в виде сетки (`⊞`) или списка (`☰`), либо запустить случайную игру (`СЛУЧАЙНАЯ`).
- По нажатию кнопки **«ЗАПУСТИТЬ (X М)»** игра активируется в Discord (процесс + IPC).
- По истечении выбранного времени активность автоматически снимается, а процесс завершается.

#### 2. Вкладка «АВТОФАРМ»
- Автоматический режим для прокачки статистики уникальных игр в профиле и поддержания активности.
- Программа случайно выбирает пачку из `N` игр (из всего каталога или только из избранного) и запускает их параллельно.
- Таймер ротации автоматически сменяет пачки с заданным интервалом (`5–20 мин`), а отдельную игру в активной пачке можно заменить в один клик.

#### 3. Вкладка «КВЕСТЫ»
- Показывает активные, доступные и завершённые квесты вашего аккаунта Discord с наградами (`Orbs`, декорации и др.) и прогресс-барами.
- **Фильтры:** `ВСЕ`, `ДОСТУПНЫЕ`, `ВИДЕО`, `ИГРОВЫЕ` и переключатель `Скрыть выполненные`.
- **Видео-квесты:** принятие и автоматическое воспроизведение прогресса в реальном времени `1x` (без подозрительных скачков), а также кнопка **«▶ ПРОЙТИ ВСЕ ВИДЕО»** для последовательного прохождения всех доступных видео-квестов.
- **Игровые квесты:** автоматический подбор `.exe`-заглушки из каталога (или `dummy_game.exe`), запуск IPC активности и фоновый `heartbeat`. Если квест поддерживает оба варианта (`ВИДЕО` или `ИГРА`), на карточке доступны обе кнопки.

#### 4. Настройки (`⚙`)
- Выбор языка интерфейса (включая меню трея) и масштаба UI.
- Включение/отключение защиты запущенных на ПК игр и сворачивания в трей.
- Включение/отключение анти-паузы видео Discord и перезапуск Discord в один клик.
- Проверка и установка обновлений с GitHub в один клик.

---

### 📦 Установка

1. Скачайте [DiscordGameFarmer_Setup.exe](https://github.com/dimalinau-lab/Discord-Game-Activity-Manager/releases/latest/download/DiscordGameFarmer_Setup.exe) со страницы [Релизов](https://github.com/dimalinau-lab/Discord-Game-Activity-Manager/releases).
2. Запустите файл установки (права администратора не требуются).
3. Программа установится в `%LOCALAPPDATA%\Programs\DiscordGameFarmer` и создаст ярлыки в меню «Пуск» и на Рабочем столе.

---

### 🛠️ Сборка из исходников

Требования:
- Установленный компилятор [Rust](https://rustup.rs/) (версия 1.75+).
- ОС Windows 10/11 (x64).

```bash
# Клонировать репозиторий
git clone https://github.com/dimalinau-lab/Discord-Game-Activity-Manager.git
cd Discord-Game-Activity-Manager

# Сборка оптимизированного релиза (build.rs автоматически соберёт dummy_game.exe при первом запуске)
cargo build --release --bin dummy_game --bin discord-game-farmer

# Запуск модульных тестов
cargo test

# Бинарники появятся в target/release/
# - discord-game-farmer.exe
# - dummy_game.exe
```

---
---

## 🇬🇧 In English

### 🌟 Overview

**Discord Game Activity Manager** is an ultra-lightweight, high-performance native Windows desktop application engineered for:
1. **Completing Discord Quests** (Orbs, avatar decorations, profile frames, Nitro perks) without downloading 50–150 GB game clients.
2. **Discord Activity Badge Farming** by automatically rotating batches of verified games directly in your Discord profile.

---

### 🚀 Key Features

- ⚡ **Dual-Layer Hybrid Engine (100% Discord Recognition Guarantee):**
  - **Discord Local IPC (`\\.\pipe\discord-ipc-0`):** Sends `SET_ACTIVITY` frames directly over Discord's local pipe socket with official verified Application Client IDs. Shows *«Playing ...»* status with verified artwork and elapsed timer instantly.
  - **Process & Window Hooks (Stub Processes):** Spawns low-memory stub binaries matching registered Win32 `.exe` names required by Discord window/process scanner for Quest completion.
- 📚 **25,000+ Verified Discord Titles with Startup Auto-Sync:**
  - Normalized and sanitized database (zero CJK tofu or unrenderable glyphs).
  - Automatically syncs in the background on startup (and via the `↻` button) with Discord's `applications/detectable` API and saves a local `games_db_cache.json`, picking up newly added games automatically.
  - Fast search with multi-word matching and localized aliases (`COD`, `GTA`, `Warcraft`, `Genshin`, `Petit Planet`, etc.), favorites (`★`), and sorting (`Name A–Z`, `Name Z–A`, `Favorites first`, `.EXE first`).
- 🖼️ **Cascade Icon Loader:**
  - Fetches icons and descriptions asynchronously using `detectable` hashes (`icon_hash` & `cover_image_hash`), Discord RPC API, and Steam store artwork (auto-cropped to square PNG) with local caching in `icon_cache/`.
- 🛡️ **PC Protection, System Tray & Quest Video Anti-Pause:**
  - Stubs consume **0% CPU** and **~1.5 MB RAM**.
  - **Smart Protection:** Automatically scans running processes and ignores games currently played on your PC (e.g. CS2, Dota 2, Steam).
  - **System Tray & Video Anti-Pause:** Minimize-to-tray, quick tray menu controls, and a built-in Discord video anti-pause patch for Quest playback.
- 🎯 **«QUESTS» Tab (Play, Video, Stream & Activity Quests):**
  - Automatically syncs account quests from `/quests/@me` and targeted placements `/quests/get-decisions` (`Discord`, `PTB`, `Canary`) using local encrypted session token extraction (`DPAPI + AES-GCM`).
  - Supports video quests (`WATCH_VIDEO`, `WATCH_VIDEO_ON_MOBILE`) paced at a natural **1x real-time** cadence (`8–12s` progress intervals and natural pauses between batch quests), desktop/activity/stream quests (`PLAY_ON_DESKTOP`, `PLAY_ON_DESKTOP_V2`, `PLAY_ACTIVITY`, `STREAM_ON_DESKTOP`), plus non-automatable platform badges (`XBOX`, `PS`, `ACHIEVEMENT`).
  - In-app quest enrollment, dual launch buttons (`▶ VIDEO` / `▶ PLAY`) when a quest allows both, filters (`ALL`, `AVAILABLE`, `VIDEO`, `PLAY`), hide-completed toggle, and one-click **«▶ COMPLETE ALL VIDEOS»** batch mode.
- 🔄 **Atomic In-Place Auto-Updater:**
  - In-place executable swap avoiding Windows file locks (`ERROR_ACCESS_DENIED`).
  - No administrator UAC prompts required.
- 🌍 **Internationalization & Responsive UI:**
  - Full UI and tray menu localization in 3 languages: Russian, Ukrainian, English.
  - 4 UI scale factors (100%, 115%, 130%, 145%) powered by native Windows Segoe UI typography.

---

### 🕹️ Operating Modes

#### 1. «CATALOG» Tab
- Search any Discord title in grid (`⊞`) or list (`☰`) view, filter by favorites (`★`), or hit **«RANDOM»** to launch a random game.
- Hit **«LAUNCH (X M)»** to run the game activity (stub process + Discord IPC).
- The timer automatically clears presence and terminates processes once the session expires.

#### 2. «AUTO FARM» Tab
- Automatic mode to rotate batches of `N` verified games (from the full catalog or favorites only).
- Rotates batches automatically on the configured interval (`5–20 min`), with single-click replacement for individual games in the active batch.

#### 3. «QUESTS» Tab
- Displays active, available, and completed Discord quests with reward badges (`Orbs`, decorations, etc.) and live progress bars.
- **Filters:** `ALL`, `AVAILABLE`, `VIDEO`, `PLAY` plus a `Hide completed` toggle.
- **Video Quests:** Enrolls and reports playback progress at natural `1x` real-time pacing (`8–12s` intervals), with a **«▶ COMPLETE ALL VIDEOS»** button to process all pending video quests sequentially.
- **Play / Activity / Stream Quests:** Automatically pairs the matching `.exe` stub (or `dummy_game.exe`) with Discord IPC and background quest heartbeats. Quests offering both Video and Play options show both launch buttons.

#### 4. Settings (`⚙`)
- Interface language (including tray menu) and UI scale adjustments.
- Running PC game collision avoidance and minimize-to-tray toggles.
- Discord video anti-pause toggle and one-click Discord restart.
- One-click GitHub update check and upgrade.

---

### 📦 Installation

1. Download [DiscordGameFarmer_Setup.exe](https://github.com/dimalinau-lab/Discord-Game-Activity-Manager/releases/latest/download/DiscordGameFarmer_Setup.exe) from [Releases](https://github.com/dimalinau-lab/Discord-Game-Activity-Manager/releases).
2. Run the installer (standard user privileges, no UAC prompt).
3. Installs cleanly to `%LOCALAPPDATA%\Programs\DiscordGameFarmer` with Start Menu and Desktop shortcuts.

---

### 🛠️ Building from Source

Prerequisites:
- [Rust toolchain](https://rustup.rs/) (stable 1.75+).
- Windows 10/11 (x64).

```bash
# Clone the repository
git clone https://github.com/dimalinau-lab/Discord-Game-Activity-Manager.git
cd Discord-Game-Activity-Manager

# Build optimized release binaries (build.rs automatically ensures dummy_game.exe on clean clones)
cargo build --release --bin dummy_game --bin discord-game-farmer

# Run unit tests
cargo test

# Binaries located at target/release/:
# - discord-game-farmer.exe
# - dummy_game.exe
```

---

### 📄 License

Distributed under the [MIT License](LICENSE).

