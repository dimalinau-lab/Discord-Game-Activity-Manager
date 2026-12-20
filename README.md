# 🎮 Discord Game Activity Manager

<p align="center">
  <img src="app_icon.png" width="96" height="96" alt="Discord Game Activity Manager Logo" />
</p>

<p align="center">
  <strong>Мощный десктопный менеджер игровой активности и квестов Discord нового поколения</strong><br>
  <em>A high-performance desktop Discord game activity and quest farming manager written in Rust.</em>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Version-v0.2.29-5865F2" alt="Version v0.2.29" />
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
  - Если картинки нет, приложение проверяет известные обложки по ID и ищет публичное название игры в Microsoft Store и Steam. Названия пользовательских игр не отправляются. Если совпадений нет, остаются инициалы. Повторный поиск доступен через сутки; временные сбои сети допускают повторную попытку через 5 секунд без записи суточной отметки. Исправные локальные PNG открываются без запросов к сети.
- 🛡️ **Защита ПК, системный трей и анти-пауза квестов:**
  - Процессы-заглушки потребляют **0% CPU** и **~1.5 МБ RAM**.
  - **Smart Protection:** программа автоматически сканирует запущенные на ПК процессы и исключает из ротации игры, в которые вы реально играете (CS2, Dota, Steam и т.д.).
  - **Системный трей и Анти-пауза видео:** сворачивание в трей, быстрые действия из меню трея и встроенный патч анти-паузы видео для старого клиента Discord (при активном Discord Phoenix секция автоматически скрывается).
- 🔐 **3 режима работы и безопасное хранение токена (Windows DPAPI):**
  - **Классический режим (Старый Discord · не Phoenix):** автоматически считывает локальную сессию (`DPAPI + AES-GCM`) и открывает вкладку «Квесты».
  - **Phoenix · Без вкладки «Квесты» (Безопасный):** не использует токен и скрытые запросы в API; вкладка «Квесты» и блок токена скрываются, а сохранённый токен удаляется из `settings.json`.
  - **Продвинутый Phoenix (Токен из браузера):** открывает пошаговую инструкцию со скриншотами, предупреждением о рисках, автоматической очисткой кавычек и проверкой через Discord API. При включённом сохранении токен шифруется в `settings.json` через **Windows DPAPI** и скрывается точками в интерфейсе.
- 🎯 **Вкладка «КВЕСТЫ» (Игры, Видео и Активности):**
  - Синхронизация квестов аккаунта из `/quests/@me` и промо-плейсментов `/quests/get-decisions`.
  - Поддержка видео-квестов (`WATCH_VIDEO`, `WATCH_VIDEO_ON_MOBILE`) с умеренным ускорением **~1.25x** (шаг `8–10 сек` каждые `~6.4–8.0 сек`, буфер `+6 сек` и паузы `3–5.5 сек` между квестами), игровых квестов и активностей (`PLAY_ON_DESKTOP`, `PLAY_ON_DESKTOP_V2`, `PLAY_ACTIVITY`).
  - Безопасная поддержка **`ACHIEVEMENT_IN_ACTIVITY`**: точный прогресс по шагам (`0/4`, `0/5` вместо `0/1 мин`), подсказка `task_description` при наведении, принятие квеста и кнопка **«▶ В DISCORD»** для прямого запуска активности через клиент Discord (без авто-подмены OAuth2/`discordsays.com`).
  - Отображение неподдерживаемых типов (`STREAM_ON_DESKTOP`, `PLAY_ON_XBOX`, `PLAY_ON_PLAYSTATION`) с бейджем `ТОЛЬКО DISCORD`.
  - Принятие квестов (`ПРИНЯТЬ КВЕСТ`), двойной выбор (`▶ ВИДЕО` / `▶ ИГРА`), быстрая привязка `.exe` прямо с карточки (`+ .EXE`), фильтры (`ВСЕ`, `ДОСТУПНЫЕ`, `ВИДЕО`, `ИГРОВЫЕ`), скрытие выполненных и пакетный запуск **«▶ ПРОЙТИ ВСЕ КВЕСТЫ»** с защитой от застоя (4 heartbeat без прогресса), баннером итогов/пропусков и balloon-уведомлением в трее.
- 🔗 **Прямой запуск квестов в Discord Desktop:**
  - Вместо открытия веб-браузера deep link `discord://-/quests/...` передаётся напрямую в запущенный или установленный клиент Discord (`--url -- discord://...`).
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
- Таймер завершает сеанс. Проверяйте выполнение квеста и доступность награды в Discord. Счётчик суммирует время активных сеансов, включая задержки отрисовки и исключая паузы между запусками.

#### 2. Вкладка «АВТОФАРМ»
- Автоматический режим для прокачки статистики уникальных игр в профиле и поддержания активности.
- Программа случайно выбирает пачку из `N` игр (из всего каталога или только из избранного) и запускает их параллельно.
- Таймер ротации автоматически сменяет пачки с заданным интервалом (`5–20 мин`), а отдельную игру в активной пачке можно заменить в один клик.
- Ротация продолжается при переходе на другие вкладки и в настройки. Если подходящей замены нет или новый процесс не запустился, текущая игра остаётся в пачке.

#### 3. Вкладка «КВЕСТЫ»
- Показывает активные, доступные и завершённые квесты вашего аккаунта Discord с наградами (`Orbs`, декорации и др.) и прогресс-барами (скрывается в безопасном режиме без токена).
- **Фильтры:** `ВСЕ`, `ДОСТУПНЫЕ`, `ВИДЕО`, `ИГРОВЫЕ` и переключатель `Скрыть выполненные`.
- **Видео-квесты:** принятие и автоматическое воспроизведение прогресса в темпе `~1.25x` (`8–10 сек` каждые `~6.4–8.0 сек` с буфером `+6 сек`), а также кнопка **«▶ ПРОЙТИ ВСЕ КВЕСТЫ»** для последовательного прохождения всех доступных видео- и игровых квестов с детекцией застоя, баннером итогов и уведомлением в трее.
- После пяти ошибок отправки прогресса подряд одиночный видеоквест останавливается, причина остаётся в журнале. После перезапуска очереди события и сообщения предыдущего запуска игнорируются.
- **Игровые квесты:** автоматический подбор `.exe`-заглушки из каталога (или быстрая привязка кнопкой `+ .EXE` прямо на карточке), запуск IPC активности и фоновый `heartbeat` каждые 30 сек. Если квест поддерживает оба варианта (`ВИДЕО` или `ИГРА`), на карточке доступны обе кнопки.
- **Квесты `ACHIEVEMENT_IN_ACTIVITY`:** отображают реальное число шагов (`0/4`, `0/5`), условие при наведении, автоматически принимаются в пакетном режиме и открываются кнопкой **«▶ В DISCORD»** прямо в клиенте Discord для безопасного ручного прохождения.

#### 4. Настройки (`⚙`)
- **Кеш иконок.** Здесь видны размер и число иконок. «Обновить размер» повторяет подсчёт. «Проверить и восстановить» проверяет PNG и пытается загрузить повреждённые изображения заново. При недоступной сети дождитесь подключения и повторите проверку. Для очистки нажмите «Очистить», затем «Да, очистить».
- Подсчёт и очистка охватывают иконки, описания, отметки об отсутствии изображения и временные PNG с числовым ID. Индекс каталога `meta.json`, пользовательские игры и настройки сохраняются. Иконки загружаются заново по мере открытия карточек.
- При переходе в безопасный режим приложение останавливает квесты и игнорирует опоздавшие ответы. Обычная локальная игра может продолжаться. В трее таймер и команды работают со скрытым окном.
- Если `settings.json` повреждён, приложение сообщает об этом в журнале. Перед первой успешной заменой оно сохраняет исходные данные рядом в `settings.corrupt-<дата и время>.json`. Храните эту копию в тайне, как и основной файл настроек.
- Выбор языка интерфейса (включая меню трея), масштаба UI и 2.5D параллакс-фона (`Выкл` / `Obsidian Phoenix` / `ZZZ · Phoenix Reffaella` / `Genshin · Царица` / `Endfield · Kay`).
- Переключение между 3 режимами работы: *Классический (Старый Discord)*, *Phoenix · без вкладки «Квесты» (Безопасный)* и *Продвинутый Phoenix (Токен из браузера)*.
- **Боковое меню** — кнопка ☰ раскрывает подписи, «Свернуть» оставляет значки. Выбор запоминается на этом компьютере. При ширине меньше 690 точек меню компактное. Фон и непрозрачность меню совпадают с основными панелями, текущий раздел выделен цветом акцента. В нижней строке отображается состояние, подробности доступны по кнопке журнала. В «Автофарме» полоса и таймер показывают время до следующей смены игр. Из трея можно открыть настройки, статистику и переключить звук.
- **Каталог** запоминает вид (сетка / список) и сортировку; переключение вида сохраняет загруженные обложки, а поиск учитывает несколько слов и отдельные числа в названии игры. Если ничего не найдено, можно сбросить поиск и фильтр избранного одной кнопкой.
- **Настройки** показывают группы изменений перед загрузкой профиля. Повреждённые файлы защищены от перезаписи. После исправления нажмите «Перечитать профили». В разделе «Внешний вид» можно сбросить оформление отдельно.
- **Статистика** — время работы программы, график запусков за 7 или 30 дней, итоги за период, календарь с переходом к прошлым месяцам и топ-10. Учёт начинается с v0.2.28. В `activity.json` сохраняются секунды работы, даты, счётчики и числовые ID игр. Запуски без ID учитываются только на графике и в календаре. В режиме стримера названия скрыты.
- **Внешний вид** — четыре акцентных цвета и непрозрачность панелей от 45 до 100 %. Акцент применяется к навигации, основным кнопкам, ползункам и календарю. Ползунок непрозрачности меняет также заливку карточек, графика, диагностики и неактивных кнопок. Текст и цветовые индикаторы остаются непрозрачными.
- **Локальные профили** — откройте «Кеш и данные», сохраните параметры в один из трёх слотов или загрузите копию и подтвердите применение. `preferences-backup.json` хранит последнюю версию переносимых параметров, `preferences-previous.json` — предыдущую. Аккаунт, история, статистика и параметры запуска Windows исключены.
- **Поиск** — Ctrl+F фильтрует восемь разделов, Escape очищает запрос. На узком экране меню расположено сверху.
- **Конфиденциальность** — для новых профилей токен действует только в текущем сеансе. Хранение через Windows DPAPI включается отдельно. Старые профили с сохранённым токеном сохраняют этот выбор. Раскрытие требует подтверждения и ограничено 10 секундами. Режим стримера скрывает журнал и запрещает раскрытие.
- **Диагностика** — состояние клиента, IPC, каталога, настроек и кеша. В отчёт не попадают журнал, пути и данные аккаунта.
- **Запуск** — отдельно настраиваются регистрация в Windows, запуск в трее и запуск ротации при входе (`--autostart`). Ротация по умолчанию отключена. Закрытие в трей и защита запущенных игр остаются независимыми.
- **Производительность** — 15, 30, 60 или 120 кадров/с для фона. Экономичный режим отключает параллакс и запрашивает перерисовку каждые 200 мс в простое.
- **Кеш и данные** — здесь находятся управление кешем и перенос настроек. Для переноса создайте новый JSON через экспорт. Профиль не включает токен, историю, автозапуск или режим работы. Не передавайте `settings.json` и его резервные копии.
- **Уведомления** — таймер, окончание очереди, ошибки связи и обновления включаются по отдельности. Доступны громкость и тихие часы. Одинаковое начало и окончание отключают уведомления на весь день.
- Включение/отключение анти-паузы видео (для старого Discord) и перезапуск Discord в один клик.
- Проверка и установка обновлений с GitHub в один клик.

---

### ⚠️ Риски, безопасность и ограничения (подробный разбор по режимам)

> [!WARNING]
> Любая автоматизация пользовательского аккаунта Discord (отправка HTTP-запросов с токеном пользователя, ускоренная отправка прогресса квестов, модификация клиентских файлов) формально противоречит **Terms of Service (ToS)** и политике **Inauthentic Engagement** Discord. Используйте функции программы осознанно и выбирайте уровень риска под свои задачи.

#### Матрица рисков по сценариям использования

| Сценарий / Функция | Что делает программа технически | Уровень риска | Возможные последствия | Как минимизировать риск |
| :--- | :--- | :--- | :--- | :--- |
| **1. Безопасный режим (`Phoenix · Без вкладки «Квесты»`)** | Не читает токен, не отправляет запросы в Discord Quest HTTP API, удаляет сохранённый токен из `settings.json`. Использует только локальный IPC и `.exe`-заглушку. | **Минимальный** | Практически нулевой риск со стороны API; квесты засчитывает сам официальный клиент Discord. | Используйте этот режим по умолчанию, особенно на основном аккаунте: принимайте квесты и забирайте награды/капчу вручную в Discord. |
| **2. «КАТАЛОГ» и «АВТОФАРМ» (Local IPC + `.exe`-заглушка)** | Подключается к локальному pipe `\\.\pipe\discord-ipc-0` (`SET_ACTIVITY`) и запускает процесс-заглушку `dummy_game.exe` с нужным именем `.exe`. | **Низкий** | Имитация присутствия игры (Rich Presence). Редкие санкции; возможен конфликт, если запущена реальная онлайн-игра с античитом с похожим процессом. | Включайте защиту «Игнорировать игры, запущенные на ПК»; не ставьте слишком частую ротацию (`5 мин` с большим пулом лучше, чем постоянные переключения каждые пару секунд) и выключайте перед запуском соревновательных игр с kernel-античитами. |
| **3. Игровые квесты в Безопасном режиме (ручной `enroll` + заглушка)** | Вы сами нажимаете «Принять» в Discord, запускаете игру-заглушку здесь, а `heartbeat` шлёт сам клиент Discord. | **Низкий** | Discord видит локальный процесс-заглушку с нужным `.exe` именем и стандартную телеметрию клиента. | Запускайте по одному квесту на реальное требуемое время (обычно 15 мин), после завершения останавливайте процесс. |
| **4. Классический режим (автоизвлечение токена из LevelDB)** | Читает зашифрованный локальный токен из `%APPDATA%\discord*\Local Storage\leveldb` (DPAPI + AES-GCM) и обращается к `/quests/@me`, `/enroll`, `/heartbeat`, `/video-progress`. | **Средний / Высокий** | Автоматизация через пользовательский токен (self-botting) запрещена ToS; возможны предупреждения, временная блокировка квестов (обычно ~14 дней) или ограничения аккаунта при аномальной активности. | Не используйте на критически важных аккаунтах; проверяйте частоту запросов; при работе только с обычными игровыми квестами переключайтесь в Безопасный режим. |
| **5. Продвинутый Phoenix (ручной ввод токена из браузера)** | По выбору пользователя хранит введённый токен в `settings.json` (зашифрованным через **Windows DPAPI**) и использует его для тех же Quest API запросов. | **Средний / Высокий** | Аналогично классическому режиму + риск компрометации токена, если вы случайно передадите `settings.json` вместе с профилем Windows или вставите токен на стороннем сайте. | Никому не передавайте свой токен; используйте встроенное шифрование DPAPI; для отключения сотрите токен / перейдите в Безопасный режим (токен удалится автоматически). |
| **6. Игровые квесты с API-heartbeat (`PLAY_ON_DESKTOP` / `PLAY_ACTIVITY`)** | Запускает `.exe`-заглушку + IPC и шлёт `POST /quests/{id}/heartbeat` каждые `30 сек` до достижения цели. | **Средний** | При завышенной частоте, сбое заглушки или одновременных сессиях возможна детекция аномалии. | Программа сама ограничивает темп (`30 сек`), сбрасывает застой после 4 пустых ответов и не запускает несколько квестов параллельно. |
| **7. Видео-квесты (`WATCH_VIDEO` / `WATCH_VIDEO_ON_MOBILE`, `~1.25x`)** | Шлёт `POST /quests/{id}/video-progress` шагами `8–10 сек` раз в `~6.4–8.0 сек` (буфер `+6 сек` после `enroll`), в пакетном режиме — паузы `3–5.5 сек` между квестами. | **Средний / Высокий** | Передача прогресса быстрее `1x` и без реального видеоплеера может помечаться антифродом Discord как *Inauthentic Engagement* (ограничение доступа к квестам / бан квестов). | Не запускайте десятки квестов подряд без перерыва; в пакетном режиме уже вшит щадящий темп `~1.25x` и случайные задержки (jitter), но риск выше, чем при реальном просмотре в клиенте. |
| **8. Квесты `ACHIEVEMENT_IN_ACTIVITY` (мини-игры `discordsays.com`)** | Программа **только** читает шаги (`0/4`, `0/5`), делает `enroll` и открывает квест в клиенте Discord кнопкой **«▶ В DISCORD»**. | **Минимальный** *(в нашей реализации)* | При ручном запуске через клиент Discord риска нет. *(Попытки авто-подмены через OAuth2 `/oauth2/authorize` и фейковые запросы на `discordsays.com` несут **критический риск** бана — поэтому сознательно не реализованы.)* | Проходите такие 1–2 минутные активности вручную в открывшемся окне Discord. |
| **9. Анти-пауза видео (патч `index.js` Electron Discord)** | Патчит файл запуска модуля `discord_desktop_core` (с резервной копией `index.js.bak`), блокируя `blur` / `visibilitychange` и программную паузу видео. | **Низкий / Средний** | Модификация клиентских файлов Electron (формально client mod). После обновлений Discord патч сбрасывается и может требовать повторного включения. | Используется только на классическом Electron-клиенте (на Phoenix скрыта); при проблемах отключается в один клик с возвратом `index.js.bak`. |

#### Практические рекомендации по безопасности
1. **Если максимальная сохранность аккаунта в приоритете:** выберите режим **«Phoenix · Без вкладки Квесты (Безопасный)»** и используйте только локальные `.exe`-заглушки + IPC, а квесты принимайте и завершайте в самом клиенте Discord.
2. **Если используете вкладку «Квесты»:** не оставляйте программу фармить круглосуточно, не запускайте параллельно сторонние скрипты/Vencord-плагины для квестов на том же аккаунте и не делитесь файлом `settings.json`.
3. **Защита от античитов:** при запуске реальных игр с античитом (Vanguard, EAC, BattlEye, FACEIT) полностью останавливайте фарм кнопкой **«Остановить»**.
4. **Токен аккаунта:** никогда не вставляйте токен в открытом виде в сторонние инструменты. При сохранении токен шифруется средствами **Windows DPAPI** (расшифровка возможна только под вашей учётной записью Windows на этом же ПК).

---

### 🆕 Изменения в v0.2.27–v0.2.29 (после v0.2.26)

- **Центр настроек (v0.2.27):** 8 разделов с поиском (`Ctrl+F` / `Escape`), приватностью токена по умолчанию только на текущий сеанс (DPAPI — опционально, раскрытие на 10 сек), диагностикой без секретов и путей, раздельным управлением автозапуском (`--autostart`), производительностью фона (15–120 FPS + экономичный режим 200 мс), уведомлениями с тихими часами и экспортом переносимого JSON.
- **Локальная статистика и профили (v0.2.28):** отдельная вкладка «Статистика» (`activity.json`: время работы, график 7/30 дней, календарь, топ-10 с поддержкой режима стримера), сворачиваемое боковое меню (автокомпактное ниже 690 pt), 3 слота локальных профилей и двойная резервная копия (`preferences-backup.json` / `preferences-previous.json`).
- **Резервные обложки, оформление и устойчивость (v0.2.29):** догрузка отсутствующих обложек по известным ID и публичным названиям (Microsoft Store, Steam) с кэшем `v3` на 24 ч и повтором через 5 с при сетевом сбое; 4 акцента и единый ползунок непрозрачности панелей (45–100 %); предпросмотр отличий при применении профиля; защита повреждённых профилей и копий от перезаписи + кнопка «Перечитать профили»; сохранение вида/сортировки каталога и улучшенный пословный поиск с числами.
- **Известный остаток ручных проверок:** [003-settings-center T009](specs/003-settings-center/tasks.md) (системный диалог выбора файла Windows, реальный звук и фактический автозапуск после входа в Windows).

---

### 📦 Установка

1. **Установщик EXE (рекомендуется):** скачайте `DiscordGameFarmer_Setup.exe` со страницы [Релизов](https://github.com/dimalinau-lab/Discord-Game-Activity-Manager/releases) и запустите — права администратора не требуются, установка выполняется в `%LOCALAPPDATA%\Programs\DiscordGameFarmer` с ярлыками в меню «Пуск» и на Рабочем столе.
2. **Установщик MSI:** `DiscordGameFarmer-v0.2.29-x64.msi` (стандартный пакет Windows Installer без требования UAC).
3. **Portable ZIP:** `DiscordGameFarmer-v0.2.29-portable.zip` — распакуйте в любую папку и запустите `discord-game-farmer.exe`.
4. **Отдельный EXE и контрольные суммы:** `discord-game-farmer.exe` для прямой замены и `SHA256SUMS.txt` для проверки всех четырёх файлов.

---

### 🛠️ Сборка из исходников

Требования:
- Установленный компилятор [Rust](https://rustup.rs/) (зависимости требуют как минимум 1.90, сборка проверена на 1.99.1).
- ОС Windows 10/11 (x64).

```bash
# Клонировать репозиторий
git clone https://github.com/dimalinau-lab/Discord-Game-Activity-Manager.git
cd Discord-Game-Activity-Manager

# Сборка оптимизированного релиза (build.rs автоматически соберёт dummy_game.exe при первом запуске)
cargo build --release --bin dummy_game --bin discord-game-farmer

# Проверка кода и запуск тестов
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked

# Сборка MSI для Windows x64 в PowerShell
pwsh -File ./build_msi.ps1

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
  - Missing icons use known covers by ID or matching public game titles from Microsoft Store and Steam. Custom titles are never sent to these stores. Unmatched games keep their initials and become eligible for another lookup after 24 hours; transient network failures retry after 5 seconds without creating a 24-hour miss marker. Valid local PNGs open offline without store requests.
- 🛡️ **PC Protection, System Tray & Quest Video Anti-Pause:**
  - Stubs consume **0% CPU** and **~1.5 MB RAM**.
  - **Smart Protection:** Automatically scans running processes and ignores games currently played on your PC (e.g. CS2, Dota 2, Steam).
  - **System Tray & Video Anti-Pause:** Minimize-to-tray, quick tray controls, and a built-in video anti-pause patch for the classic Discord client (automatically hidden when Discord Phoenix is active).
- 🔐 **3 Operating Modes & Windows DPAPI Token Storage:**
  - **Classic Mode (Old Discord · Not Phoenix):** Automatically reads the local client session (`DPAPI + AES-GCM`) and enables the Quests tab.
  - **Phoenix · No Quests Tab (Safe):** No token reading or hidden API requests; hides the Quests tab and token section and deletes any stored token from `settings.json`.
  - **Advanced Phoenix (Browser Token):** Step-by-step setup modal with 4 screenshots, risk warning, automatic quote stripping, and Discord API verification. When saved, tokens are encrypted in `settings.json` with **Windows DPAPI** and masked in the UI.
- 🎯 **«QUESTS» Tab (Play, Video & Activity Quests):**
  - Syncs account quests from `/quests/@me` and targeted placements `/quests/get-decisions`.
  - Supports video quests (`WATCH_VIDEO`, `WATCH_VIDEO_ON_MOBILE`) paced at a conservative **~1.25x** speed (`8–10s` steps every `~6.4–8.0s`, `+6s` enrollment buffer, and `3–5.5s` batch pauses) and desktop/activity quests (`PLAY_ON_DESKTOP`, `PLAY_ON_DESKTOP_V2`, `PLAY_ACTIVITY`).
  - Safe **`ACHIEVEMENT_IN_ACTIVITY`** support: accurate step progress (`0/4`, `0/5` instead of `0/1 min`), `task_description` hover tooltips, quest enrollment, and a **«▶ IN DISCORD»** button to open the activity directly in the Discord Desktop client (no risky OAuth2 / `discordsays.com` spoofing).
  - Clear `DISCORD ONLY` badges for unsupported platforms (`STREAM_ON_DESKTOP`, `PLAY_ON_XBOX`, `PLAY_ON_PLAYSTATION`).
  - In-app quest enrollment, dual launch buttons (`▶ VIDEO` / `▶ PLAY`), inline `+ .EXE` assignment on cards missing a `.exe`, filters (`ALL`, `AVAILABLE`, `VIDEO`, `PLAY`), hide-completed toggle, and one-click **«▶ COMPLETE ALL QUESTS»** batch mode with stall detection (4 stalled heartbeats), rewards summary banner, and tray balloon notifications.
- 🔗 **Direct Discord Desktop Deep Linking:**
  - Passes `discord://-/quests/...` directly to the running or installed Discord Desktop client (`--url -- discord://...`) instead of opening a web browser.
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
- Check Discord for quest completion and reward availability. The timer only ends the session. Total active time includes delays between frames and excludes idle time between runs.

#### 2. «AUTO FARM» Tab
- Automatic mode to rotate batches of `N` verified games (from the full catalog or favorites only).
- Rotates batches automatically on the configured interval (`5–20 min`), with single-click replacement for individual games in the active batch.
- Rotation continues on other tabs and in Settings. The current game stays in the batch if no replacement is available or the new process fails to start.

#### 3. «QUESTS» Tab
- Displays active, available, and completed Discord quests with reward badges (`Orbs`, decorations, etc.) and live progress bars (hidden in Safe No-Quests Phoenix mode).
- **Filters:** `ALL`, `AVAILABLE`, `VIDEO`, `PLAY` plus a `Hide completed` toggle.
- **Video Quests:** Enrolls and reports playback progress at `~1.25x` pacing (`8–10s` steps every `~6.4–8.0s` with a `+6s` enrollment drift buffer), with a **«▶ COMPLETE ALL QUESTS»** button to process all pending video and play quests sequentially with stall detection, rewards summary banner, and tray notifications.
- A single video quest stops after five consecutive progress reporting errors and logs the reason. Restarting the queue discards events and messages from the previous run.
- **Play / Activity Quests:** Automatically pairs the matching `.exe` stub (or offers an inline `+ .EXE` button when missing from the catalog) with Discord IPC and background quest heartbeats every 30s. Quests offering both Video and Play options show both launch buttons.
- **`ACHIEVEMENT_IN_ACTIVITY` Quests:** Displays real step counters (`0/4`, `0/5`), hover task descriptions, auto-enrollment in batch mode, and a **«▶ IN DISCORD»** button to launch the embedded activity safely inside Discord Desktop.

#### 4. Settings (`⚙`)
- **Icon cache.** View the size and icon count, refresh the figures, or select **Check and repair** to retry damaged PNGs. If the network is unavailable, retry once connected. **Clear** requires confirmation.
- The total covers numeric game IDs with cached icons, descriptions, missing-image markers and temporary PNGs. Clearing preserves the catalog index `meta.json`, custom games and settings. Cards reload icons on demand.
- Safe mode stops quest processing and ignores late responses. Local games can continue. Timers and tray commands work while the window is hidden.
- Invalid settings are reported in the log. Before replacing a damaged `settings.json`, the app keeps its original bytes in `settings.corrupt-<timestamp>.json` beside the file. Keep backups private.
- Interface language (including tray menu), UI scale, and 2.5D parallax backdrop (`Off` / `Obsidian Phoenix` / `ZZZ · Phoenix Reffaella` / `Genshin · Tsaritsa` / `Endfield · Kay`).
- Switch between 3 operating modes: *Classic Mode (Old Discord)*, *Phoenix · No Quests Tab (Safe)*, and *Advanced Phoenix (Browser Token)*.
- **Sidebar** — use ☰ to show labels or Collapse to hide them. The choice is stored locally. Below 690 points the sidebar stays compact. The sidebar shares the page backdrop and panel opacity. The selected section uses the accent color. The footer shows status, with details available in Logs. Rotation shows progress and remaining time. The tray provides shortcuts to settings, statistics and sound.
- **Catalog** remembers layout (grid / list) and sorting, keeps loaded covers across view switches, and supports multi-word search including standalone numbers in game titles. Clear the search and favorites filter together when there are no matches.
- **Settings** previews changes before applying a profile. Damaged profiles are protected from overwrite. Select “Reload profiles” after repairing files. Appearance can be reset separately.
- **Statistics** — app uptime, a 7/30-day launch chart, period totals, a browsable monthly calendar and all-time top 10. Tracking starts with v0.2.28. Local `activity.json` contains seconds, dates, counts and numeric game IDs. Launches without IDs count towards daily totals only. Streamer mode hides titles.
- **Appearance** — choose one of four accents and adjust panel opacity from 45 to 100%. Cards, the chart, diagnostics and inactive buttons follow this setting. Text and accent indicators stay opaque.
- **Local profiles** — use Cache & data to save up to three profiles or load and confirm a backup. `preferences-backup.json` and `preferences-previous.json` store the latest and previous portable preferences. Account data, history, statistics and Windows startup options are excluded.
- **Search** — Ctrl+F filters eight sections. Escape clears the query. Narrow windows show navigation above the content.
- **Privacy** — new profiles keep tokens for the current session only. Windows DPAPI storage is optional. Existing profiles with a saved token retain their storage preference. Reveal requires confirmation and lasts up to 10 seconds. Streamer mode hides logs and prevents reveal.
- **Diagnostics** — check client, IPC, catalog, settings and cache status. Reports omit logs, paths and account data.
- **Startup** — configure Windows registration, starting in the tray and starting rotation at sign-in (`--autostart`) independently. Rotation defaults to off. Closing to tray and running-game protection remain separate.
- **Performance** — target 15, 30, 60 or 120 FPS for background animation. Economy mode disables parallax and requests idle repaints every 200 ms.
- **Cache & data** — manage the icon cache or export preferences to a new JSON file. Profiles exclude tokens, history, startup and operating mode. Keep `settings.json` and backups private.
- **Notifications** — toggle timer, queue completion, connection errors and updates independently. Set volume and local quiet hours. Equal start and end times mute the entire day.
- Discord video anti-pause toggle (old Discord client only) and one-click Discord restart.
- One-click GitHub update check and upgrade.

---

### ⚠️ Risks, Safety & Limitations (Detailed Breakdown by Usage Mode)

> [!WARNING]
> Any automation involving a Discord user token (HTTP Quest API calls, accelerated quest progress reporting, or modifying Electron client files) violates Discord's **Terms of Service (ToS)** and **Inauthentic Engagement** policies. Choose your operating mode carefully based on your risk tolerance.

#### Risk Matrix Across Usage Scenarios

| Scenario / Feature | What the App Actually Does | Risk Level | Potential Consequences | How to Minimize Risk |
| :--- | :--- | :--- | :--- | :--- |
| **1. Safe Mode (`Phoenix · No Quests Tab`)** | Never reads or stores a token, sends zero Quest HTTP API requests, and purges any saved token from `settings.json`. Uses only Local IPC and `.exe` stubs. | **Minimal** | Virtually zero API exposure; the official Discord client handles quest acceptance, heartbeats, and reward claiming. | Recommended default for main accounts: enroll and claim rewards/captchas directly in Discord. |
| **2. «CATALOG» & «AUTO FARM» (Local IPC + `.exe` Stub)** | Connects to local pipe `\\.\pipe\discord-ipc-0` (`SET_ACTIVITY`) and spawns `dummy_game.exe` under the matching `.exe` filename. | **Low** | Local Rich Presence simulation only. Possible process-name clash if you run real anti-cheat protected online games at the same time. | Enable *"Ignore games running on PC"*, avoid hyper-aggressive rotation intervals, and stop farming before launching games with kernel anti-cheats. |
| **3. Play Quests in Safe Mode (Manual Enroll + Stub)** | You accept the quest in Discord, run the stub here, and the official Discord client sends its own heartbeats. | **Low** | Discord sees the expected `.exe` process name and normal client telemetry. | Run one quest at a time for its natural duration (~15 min) and stop it once done. |
| **4. Classic Mode (Local LevelDB Token Extraction)** | Reads encrypted local session token from `%APPDATA%\discord*\Local Storage\leveldb` (DPAPI + AES-GCM) and calls `/quests/@me`, `/enroll`, `/heartbeat`, `/video-progress`. | **Medium / High** | Automating endpoints with a user token constitutes self-botting under Discord ToS; anomalous patterns may trigger warnings, temporary quest bans (~14 days), or account flags. | Avoid using on high-value primary accounts; prefer Safe Mode when you only need desktop play quests. |
| **5. Advanced Phoenix (Browser Token)** | Optionally stores the user-supplied token in `settings.json` encrypted via **Windows DPAPI** and uses it for the same Quest API endpoints. | **Medium / High** | Same ToS exposure as Classic Mode, plus local token exposure risk if you share `settings.json` or paste your token elsewhere. | Never share your token; rely on DPAPI storage; switch back to Safe Mode to purge the token automatically. |
| **6. Play Quests via API Heartbeat (`PLAY_ON_DESKTOP` / `PLAY_ACTIVITY`)** | Runs the `.exe` stub + IPC alongside `POST /quests/{id}/heartbeat` every `30s`. | **Medium** | Anomalous heartbeat patterns or missing `.exe` stubs can trigger stalls or anti-abuse heuristics. | Keep 30s pacing (enforced), let the 4-heartbeat stall guard abort broken tasks, and run quests sequentially rather than in parallel. |
| **7. Video Quests (`WATCH_VIDEO` / `WATCH_VIDEO_ON_MOBILE`, `~1.25x`)** | Sends `POST /quests/{id}/video-progress` in `8–10s` steps every `~6.4–8.0s` (`+6s` enroll buffer, `3–5.5s` jittered pauses between quests). | **Medium / High** | Headless progress faster than `1x` real-time without an active video player can be flagged as *Inauthentic Engagement* (quest bans / account restrictions). | Avoid running large bursts continuously; `~1.25x` pacing and jitter are built in, yet watching in Discord remains safer than API spoofing. |
| **8. `ACHIEVEMENT_IN_ACTIVITY` Quests (`discordsays.com`)** | Only reads step progress (`0/4`, `0/5`), performs `/enroll`, and opens the quest in Discord Desktop via **«▶ IN DISCORD»**. | **Minimal** *(as implemented)* | Manual play inside Discord carries no automation risk. *(Silent OAuth2 `/oauth2/authorize` grants and forged `discordsays.com` progress requests carry **critical ban risk** and are intentionally not implemented.)* | Complete these short 1–2 minute mini-activities manually inside the Discord window. |
| **9. Video Anti-Pause (`index.js` Electron Patch)** | Patches `discord_desktop_core`'s `index.js` (keeping an `index.js.bak` backup) to suppress `blur` / `visibilitychange` and non-user `pause()` calls. | **Low / Medium** | Client file modification (ToS client-mod rule). Overwritten whenever Discord updates. | Only available for classic Electron Discord (hidden on Phoenix); disable anytime in one click to restore `index.js.bak`. |

#### Practical Safety Guidelines
1. **Maximum account safety:** Use **«Phoenix · No Quests Tab (Safe)»** with local `.exe` stubs + IPC, and accept/claim quests directly inside Discord.
2. **When using the Quests tab:** Avoid 24/7 farming, never stack other quest scripts/Vencord plugins simultaneously on the same account, and never share `settings.json`.
3. **Anti-cheat hygiene:** Stop all stub processes before launching games protected by kernel anti-cheats (Vanguard, EAC, BattlEye, FACEIT).
4. **Token security:** Saved tokens are encrypted via **Windows DPAPI** (`CryptProtectData`), binding decryption to your current Windows user account on that machine.

---

### 🆕 Changes in v0.2.27–v0.2.29 (since v0.2.26)

- **Settings Center (v0.2.27):** 8 searchable sections (`Ctrl+F` / `Escape`), session-only tokens by default (optional Windows DPAPI storage, 10s confirmed reveal), secret-free diagnostics, independent startup options (`--autostart`), backdrop performance controls (15–120 FPS + 200 ms economy mode), notifications with quiet hours, and portable JSON export.
- **Local Statistics & Profiles (v0.2.28):** dedicated Statistics page (`activity.json`: uptime, 7/30-day launch chart, monthly calendar, all-time top 10 with streamer mode), collapsible sidebar (auto-compact below 690 pt), 3 local profile slots, and dual backups (`preferences-backup.json` / `preferences-previous.json`).
- **Fallback Covers, Appearance & Safety (v0.2.29):** missing icon fallback via known IDs and exact public titles (Microsoft Store, Steam) with `v3` 24-hour miss markers and 5-second retry on transient failures; 4 accent colors and unified 45–100% panel opacity; profile diff preview; overwrite protection for damaged profiles/backups plus “Reload profiles”; persisted catalog layout/sorting and multi-word numeric title search.
- **Pending manual check:** [003-settings-center T009](specs/003-settings-center/tasks.md) (native Windows file dialog, audio playback, and actual launch after Windows sign-in).

---

### 📦 Installation

1. **EXE Installer (recommended):** Download `DiscordGameFarmer_Setup.exe` from [Releases](https://github.com/dimalinau-lab/Discord-Game-Activity-Manager/releases) and run it (no admin UAC required; installs to `%LOCALAPPDATA%\Programs\DiscordGameFarmer` with Start Menu and Desktop shortcuts).
2. **MSI Installer:** `DiscordGameFarmer-v0.2.29-x64.msi` (per-user Windows Installer package).
3. **Portable ZIP:** `DiscordGameFarmer-v0.2.29-portable.zip` — extract anywhere and launch `discord-game-farmer.exe`.
4. **Standalone EXE & checksums:** `discord-game-farmer.exe` for direct replacement and `SHA256SUMS.txt` covering all four release files.

---

### 🛠️ Building from Source

Prerequisites:
- [Rust toolchain](https://rustup.rs/) (dependencies require at least 1.90, build tested on 1.99.1).
- Windows 10/11 (x64).

```bash
# Clone the repository
git clone https://github.com/dimalinau-lab/Discord-Game-Activity-Manager.git
cd Discord-Game-Activity-Manager

# Build optimized release binaries (build.rs automatically ensures dummy_game.exe on clean clones)
cargo build --release --bin dummy_game --bin discord-game-farmer

# Check all targets and run tests
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked

# Build the Windows x64 MSI in PowerShell
pwsh -File ./build_msi.ps1

# Binaries located at target/release/:
# - discord-game-farmer.exe
# - dummy_game.exe
```

---

### 📄 License

Distributed under the [MIT License](LICENSE).

