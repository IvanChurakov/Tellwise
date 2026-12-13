# Interview Helper

Прозорий оверлей для Windows 11: живий транскрипт дзвінка і потокові відповіді Claude.
Дизайн: [docs/superpowers/specs/2026-12-13-interview-helper-design.md](docs/superpowers/specs/2026-12-13-interview-helper-design.md).

> Статус: етап (a) — оверлей, прозорість, click-through, гарячі клавіші. Повна інструкція (ключі, збірка) з'явиться на етапі (e).

## Вимоги

- Windows 11, WebView2 (вже є в системі)
- Node.js 20+
- Rust (stable, через rustup) + Visual Studio Build Tools з C++ (workload «Desktop development with C++»)

## Запуск у режимі розробки

```powershell
npm install
npm run tauri dev
```

## Тести

```powershell
cd src-tauri; cargo test; cargo clippy --all-targets -- -D warnings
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

Решта клавіш (відповісти, скріншот, пресети тощо) зареєстровані, але запрацюють на наступних етапах.

Налаштування зберігаються в `%APPDATA%\InterviewHelper\settings.json`.
