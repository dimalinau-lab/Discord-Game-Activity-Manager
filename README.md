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
  - **Системный трей и Анти-пауза видео:** сворачивание в трей, быстрые действия из меню трея и встроенный патч анти-паузы видео для старого клиента Discord (при активном Discord Phoenix секция автоматически скрывается).
- 🔐 **3 режима работы и безопасное хранение токена (Windows DPAPI):**
  - **Классический режим (Старый Discord · не Phoenix):** автоматически считывает локальную сессию (`DPAPI + AES-GCM`) и открывает вкладку «Квесты».
  - **Phoenix · Без вкладки «Квесты» (Безопасный):** не использует токен и скрытые запросы в API; вкладка «Квесты» и блок токена скрываются, а сохранённый токен удаляется из `settings.json`.
  - **Продвинутый Phoenix (Токен из браузера):** открывает пошаговую инструкцию со скриншотами, предупреждением о рисках, автоматической очисткой кавычек и проверкой через Discord API. Токен шифруется в `settings.json` через **Windows DPAPI** и скрывается точками в интерфейсе.
- 🎯 **Вкладка «КВЕСТЫ» (Игры, Видео и Активности):**
  - Синхронизация квестов аккаунта из `/quests/@me` и промо-плейсментов `/quests/get-decisions`.
  - Поддержка видео-квестов (`WATCH_VIDEO`, `WATCH_VIDEO_ON_MOBILE`) с умеренным ускорением **~1.25x** (шаг `8–10 сек` каждые `~6.4–8.0 сек`, буфер `+6 сек` и паузы между квестами), игровых квестов и активностей (`PLAY_ON_DESKTOP`, `PLAY_ON_DESKTOP_V2`, `PLAY_ACTIVITY`), а также отображение стрим/консольных квестов (`STREAM_ON_DESKTOP`, `XBOX`, `PS`, `ACHIEVEMENT`).
  - Принятие квестов (`ПРИНЯТЬ КВЕСТ`), двойной выбор (`▶ ВИДЕО` / `▶ ИГРА`), быстрая привязка `.exe` прямо с карточки (`+ .EXE`), фильтры (`ВСЕ`, `ДОСТУПНЫЕ`, `ВИДЕО`, `ИГРОВЫЕ`), скрытие выполненных и пакетный запуск **«▶ ПРОЙТИ ВСЕ КВЕСТЫ»** с баннером итогов/пропусков и уведомлением в трее.
- ➕ **Свои игры (`+ ИГРА`):** ручное добавление игр с подбором запущенного `.exe` процесса на ПК или автозаполнением по Discord App ID.
- 🔄 **Бесшовное автообновление (In-Place Swap):**
  - Обновление исполняемого файла «на лету» без блокировок Windows (`ERROR_ACCESS_DENIED`).
  - Установка без всплывающих окон подтверждения UAC.
- 🌍 **Мультиязычность, масштабирование UI и 2.5D-параллакс:**
  - Интерфейс и меню трея на 3 языках: Русский, Українська, English.
  - 4 масштаба интерфейса (100%, 115%, 130%, 145%) на нативном шрифте Windows Segoe UI.
  - **2.5D RGBA параллакс-фон на всех вкладках:** 4 встроенные многослойные темы (*Obsidian Phoenix*, *ZZZ · Phoenix Reffaella*, *Genshin · Царица*, *Endfield · Kay*) + режим *Выкл* (0% нагрузки на отрисовку), с реакцией на курсор и прокрутку.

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
- Показывает активные, доступные и завершённые квесты вашего аккаунта Discord с наградами (`Orbs`, декорации и др.) и прогресс-барами (скрывается в безопасном режиме без токена).
- **Фильтры:** `ВСЕ`, `ДОСТУПНЫЕ`, `ВИДЕО`, `ИГРОВЫЕ` и переключатель `Скрыть выполненные`.
- **Видео-квесты:** принятие и автоматическое воспроизведение прогресса в темпе `~1.25x` (`8–10 сек` каждые `~6.4–8.0 сек` с буфером `+6 сек`), а также кнопка **«▶ ПРОЙТИ ВСЕ КВЕСТЫ»** для последовательного прохождения всех доступных видео- и игровых квестов с детекцией застоя, баннером итогов и уведомлением в трее.
- **Игровые квесты:** автоматический подбор `.exe`-заглушки из каталога (или быстрая привязка кнопкой `+ .EXE` прямо на карточке), запуск IPC активности и фоновый `heartbeat`. Если квест поддерживает оба варианта (`ВИДЕО` или `ИГРА`), на карточке доступны обе кнопки.

#### 4. Настройки (`⚙`)
- Выбор языка интерфейса (включая меню трея), масштаба UI и 2.5D параллакс-фона (`Выкл` / `Obsidian Phoenix` / `ZZZ · Phoenix Reffaella` / `Genshin · Царица` / `Endfield · Kay`).
- Переключение между 3 режимами работы: *Классический (Старый Discord)*, *Phoenix · без вкладки «Квесты» (Безопасный)* и *Продвинутый Phoenix (Токен из браузера)*.
- Просмотр, маскировка точками (`Показать / Скрыть`), проверка через Discord API и DPAPI-шифрованное хранение токена в `settings.json` (в безопасном режиме блок скрыт, а токен удаляется).
- Включение/отключение защиты запущенных на ПК игр, сворачивания в трей и автозапуска с Windows (`--autostart`).
- Включение/отключение анти-паузы видео (для старого Discord) и перезапуск Discord в один клик.
- Проверка и установка обновлений с GitHub в один клик.

---

### 📦 Установка

1. **Установщик EXE (рекомендуется):** скачайте `DiscordGameFarmer_Setup.exe` со страницы [Релизов](https://github.com/dimalinau-lab/Discord-Game-Activity-Manager/releases) и запустите — права администратора не требуются, установка выполняется в `%LOCALAPPDATA%\Programs\DiscordGameFarmer` с ярлыками в меню «Пуск» и на Рабочем столе.
2. **Установщик MSI:** `DiscordGameFarmer-v0.2.24-x64.msi` (стандартный пакет Windows Installer без требования UAC).
3. **Portable ZIP:** `DiscordGameFarmer-v0.2.24-portable.zip` — распакуйте в любую папку и запустите `discord-game-farmer.exe`.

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
  - **System Tray & Video Anti-Pause:** Minimize-to-tray, quick tray controls, and a built-in video anti-pause patch for the classic Discord client (automatically hidden when Discord Phoenix is active).
- 🔐 **3 Operating Modes & Windows DPAPI Token Storage:**
  - **Classic Mode (Old Discord · Not Phoenix):** Automatically reads the local client session (`DPAPI + AES-GCM`) and enables the Quests tab.
  - **Phoenix · No Quests Tab (Safe):** No token reading or hidden API requests; hides the Quests tab and token section and deletes any stored token from `settings.json`.
  - **Advanced Phoenix (Browser Token):** Step-by-step setup modal with 4 screenshots, risk warning, automatic quote stripping, and Discord API verification. Tokens are encrypted in `settings.json` with **Windows DPAPI** and masked in the UI.
- 🎯 **«QUESTS» Tab (Play, Video & Activity Quests):**
  - Syncs account quests from `/quests/@me` and targeted placements `/quests/get-decisions`.
  - Supports video quests (`WATCH_VIDEO`, `WATCH_VIDEO_ON_MOBILE`) paced at a conservative **~1.25x** speed (`8–10s` steps every `~6.4–8.0s`, `+6s` enrollment buffer, and batch pauses), desktop/activity quests (`PLAY_ON_DESKTOP`, `PLAY_ON_DESKTOP_V2`, `PLAY_ACTIVITY`), plus non-automatable stream/console badges (`STREAM_ON_DESKTOP`, `XBOX`, `PS`, `ACHIEVEMENT`).
  - In-app quest enrollment, dual launch buttons (`▶ VIDEO` / `▶ PLAY`), inline `+ .EXE` assignment on cards missing a `.exe`, filters (`ALL`, `AVAILABLE`, `VIDEO`, `PLAY`), hide-completed toggle, and one-click **«▶ COMPLETE ALL QUESTS»** batch mode with rewards summary banner and tray balloon notifications.
- ➕ **Custom Games (`+ GAME`):** Add custom titles by picking a running `.exe` process or looking up metadata via Discord App ID.
- 🔄 **Atomic In-Place Auto-Updater:**
  - In-place executable swap avoiding Windows file locks (`ERROR_ACCESS_DENIED`).
  - No administrator UAC prompts required.
- 🌍 **Internationalization, Responsive UI & 2.5D Parallax:**
  - Full UI and tray menu localization in 3 languages: Russian, Ukrainian, English.
  - 4 UI scale factors (100%, 115%, 130%, 145%) powered by native Windows Segoe UI typography.
  - **4-Layer 2.5D RGBA Parallax Backdrops across all tabs:** 4 built-in themes (*Obsidian Phoenix*, *ZZZ · Phoenix Reffaella*, *Genshin · Tsaritsa*, *Endfield · Kay*) plus *Off* mode (0% idle overhead), reacting smoothly to pointer movement and scrolling.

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
- Displays active, available, and completed Discord quests with reward badges (`Orbs`, decorations, etc.) and live progress bars (hidden in Safe No-Quests Phoenix mode).
- **Filters:** `ALL`, `AVAILABLE`, `VIDEO`, `PLAY` plus a `Hide completed` toggle.
- **Video Quests:** Enrolls and reports playback progress at `~1.25x` pacing (`8–10s` steps every `~6.4–8.0s` with a `+6s` enrollment drift buffer), with a **«▶ COMPLETE ALL QUESTS»** button to process all pending video and play quests sequentially with stall detection, rewards summary banner, and tray notifications.
- **Play / Activity Quests:** Automatically pairs the matching `.exe` stub (or offers an inline `+ .EXE` button when missing from the catalog) with Discord IPC and background quest heartbeats. Quests offering both Video and Play options show both launch buttons.

#### 4. Settings (`⚙`)
- Interface language (including tray menu), UI scale, and 2.5D parallax backdrop (`Off` / `Obsidian Phoenix` / `ZZZ · Phoenix Reffaella` / `Genshin · Tsaritsa` / `Endfield · Kay`).
- Switch between 3 operating modes: *Classic Mode (Old Discord)*, *Phoenix · No Quests Tab (Safe)*, and *Advanced Phoenix (Browser Token)*.
- Masked Discord token editor (`Show / Hide`), API validation, and Windows DPAPI-encrypted persistence in `settings.json` (hidden and purged when Safe mode is active).
- Running PC game collision avoidance, minimize-to-tray, and Windows autostart (`--autostart`) toggles.
- Discord video anti-pause toggle (old Discord client only) and one-click Discord restart.
- One-click GitHub update check and upgrade.

---

### 📦 Installation

1. **EXE Installer (recommended):** Download `DiscordGameFarmer_Setup.exe` from [Releases](https://github.com/dimalinau-lab/Discord-Game-Activity-Manager/releases) and run it (no admin UAC required; installs to `%LOCALAPPDATA%\Programs\DiscordGameFarmer` with Start Menu and Desktop shortcuts).
2. **MSI Installer:** `DiscordGameFarmer-v0.2.24-x64.msi` (per-user Windows Installer package).
3. **Portable ZIP:** `DiscordGameFarmer-v0.2.24-portable.zip` — extract anywhere and launch `discord-game-farmer.exe`.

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

