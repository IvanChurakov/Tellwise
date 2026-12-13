# Interview Helper

Прозорий оверлей для Windows 11: живий транскрипт дзвінка і потокові відповіді Claude.
Дизайн: [docs/superpowers/specs/2026-12-13-interview-helper-design.md](docs/superpowers/specs/2026-12-13-interview-helper-design.md).

> Статус: етапи (a) і (b) — оверлей, гарячі клавіші, захоплення звуку й транскрипція (локальний Whisper або Deepgram). Відповіді Claude з'являться на етапі (c), повна інструкція зі збірки — на етапі (e).

## Вимоги для збірки

- Windows 11, WebView2 (вже є в системі)
- Node.js 20+
- Rust (stable, через rustup) + Visual Studio Build Tools з C++ (workload «Desktop development with C++»)
- Для локального Whisper (whisper.cpp з прискоренням на відеокарті через Vulkan):
  - [Vulkan SDK](https://vulkan.lunarg.com/) — `winget install KhronosGroup.VulkanSDK` (задає `VULKAN_SDK`)
  - CMake — `winget install Kitware.CMake`
  - LLVM (libclang для генерації FFI-біндингів) — `winget install LLVM.LLVM`

Після встановлення відкрийте новий термінал, щоб підхопилися `PATH` і `VULKAN_SDK`.

Cargo збирає в `\ih-target` у корені диска (див. `src-tauri/.cargo/config.toml`): шлях до шейдерів Vulkan у whisper.cpp інакше перевищує ліміт Windows у 260 символів.

Готовій програмі Vulkan SDK, CMake і LLVM не потрібні: Vulkan уже є в драйвері відеокарти. Якщо відеокарта недоступна, Whisper працює на процесорі, тільки повільніше.

## Запуск у режимі розробки

```powershell
npm install
npm run tauri dev
```

## Тести

```powershell
cd src-tauri; cargo test --lib; cargo clippy --all-targets -- -D warnings
```

```powershell
npm run check
```

## Гарячі клавіші за замовчуванням

| Дія | Клавіша |
|---|---|
| Показати/сховати оверлей | Ctrl+Alt+H |
| Click-through (клацання крізь вікно) | Ctrl+Alt+T |
| Прозорість + / − | Ctrl+Alt+= / Ctrl+Alt+− |
| Слухати / пауза | Ctrl+Alt+P |
| Очистити сесію | Ctrl+Alt+K |

Решта клавіш (відповісти, скріншот, пресети тощо) зареєстровані, але запрацюють на наступних етапах.

## Транскрипція

У меню ⚙ → «Розпізнавання мови» оберіть рушій:

- **Whisper (локально, безкоштовно)** — за замовчуванням. Звук не виходить за межі комп'ютера. При першому використанні натисніть «Завантажити модель»: модель Whisper (рекомендована — 574 МБ) і модель детектора голосу Silero (0,9 МБ) один раз завантажуються з huggingface.co у `%APPDATA%\InterviewHelper\models` з перевіркою SHA-256. Далі все працює офлайн.
- **Deepgram (хмара)** — найменша затримка, потрібен ключ API (⚙ → «Ключі API»; зберігається в Диспетчері облікових даних Windows як `InterviewHelper/deepgram_api_key`). Тарифікується за переданий звук; новим акаунтам дають стартовий кредит.

Далі оберіть мікрофон, пристрій звуку дзвінка і мову кожного каналу та натисніть ▶ або Ctrl+Alt+P. Прослуховування після запуску завжди на паузі.

Як працює Whisper: детектор ділить звук на фрази, приблизно щосекунди показує проміжний текст, а після паузи 0,6 с розпізнає фразу остаточно. Silero відкидає музику й шуми, а типові «фантомні» фрази Whisper («Дякую за перегляд», окреме «Дякую» тощо) фільтруються. Режим мови «Авто» обирає між українською та англійською.

Використовуйте навушники: якщо звук дзвінка йде в колонки, мікрофон чує співрозмовника, і його слова дублюються в каналі «Я».

### Тести на залізі

Захоплення звуку (програє тихий тон 440 Гц):

```powershell
cd src-tauri; cargo test --lib live_ -- --ignored --nocapture --test-threads=1
```

Whisper на власному WAV (16 кГц, моно, 16 біт) — потрібні завантажені моделі:

```powershell
cd src-tauri; $env:IH_TEST_WAV="C:\path\to\phrase.wav"; $env:IH_TEST_EXPECT="слово"; cargo test --lib live_whisper -- --ignored --nocapture --test-threads=1
```

Налаштування зберігаються в `%APPDATA%\InterviewHelper\settings.json`.
