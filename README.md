# zot-notify

Расширение [zot](https://github.com/patriceckhart/zot) для Linux Mint: показывает
нативное уведомление рабочего стола и проигрывает звук, когда модель закончила
ответ или zot ждёт подтверждения инструмента.

Аналог [zot-notifier](https://github.com/patriceckhart/zot-notifier), но с
визуальными уведомлениями через `notify-send` и отдельными переключателями для
звука и уведомлений.

## Что делает

- `turn_end` со `stop: "end"`: уведомление «zot finished» с началом ответа
  модели и короткий звук.
- `tool_confirmation_requested`: уведомление «zot needs approval» с именем
  инструмента и его превью, плюс звук.
- Пропускает промежуточные tool-use шаги, ошибки и прерванные ходы.
- `/notifier` открывает панель настроек:
  - `up` / `down`: выбор строки;
  - `enter`: переключить уведомления, звук или отправить тест;
  - `t`: отправить тестовое уведомление;
  - `esc`: закрыть панель.
- `/notifier test`: отправить тестовое уведомление без открытия панели.

Настройки сохраняются в `config.json` рядом с расширением:

```json
{
  "desktop": true,
  "sound": true
}
```

## Требования

- Linux Mint / Cinnamon (подойдёт любой Linux с freedesktop-уведомлениями).
- Rust и Cargo в `$PATH`.
- `notify-send` (пакет `libnotify-bin`).
- Один из плееров: `paplay` (пакет `pulseaudio-utils`), `pw-play` или
  `canberra-gtk-play`.

Звук берётся из системной темы freedesktop, отдельный аудиофайл не нужен.

## Установка

Локальная установка:

```bash
zot ext install /path/to/zot-notify
```

Или запуск без установки, только на одну сессию:

```bash
zot --ext /path/to/zot-notify
```

При первом запуске zot выполняет `cargo run --quiet --locked` и ждёт, пока
Cargo соберёт расширение. Первая сборка может занять несколько секунд, поэтому
запуск zot будет ждать её завершения. Последующие запуски используют
инкрементальную сборку.

Если установлен оригинальный `zot-notifier`, отключите или удалите его:
оба расширения регистрируют команду `/notifier`, и первая загруженная команда
побеждает.

## Ручной запуск и разработка

zot сам запускает расширение через `extension.json`:

```json
{
  "exec": "cargo",
  "args": ["run", "--quiet", "--locked"]
}
```

Запуск `cargo run` вручную без zot отправит `hello` в stdout и завершится по
EOF на stdin. Это нормально: протокол zot работает через stdin/stdout.

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Файлы

| Файл | Назначение |
|---|---|
| `extension.json` | манифест расширения |
| `src/main.rs` | протокол zot, события, панель `/notifier` |
| `src/config.rs` | загрузка и сохранение настроек |
| `src/notifier.rs` | `notify-send`, звук и подготовка текста |
| `config.json` | создаётся при первом изменении настроек |

## Ограничения

- Только Linux: используются `notify-send` и системные звуки freedesktop.
- Уведомление показывает начало ответа модели, а не весь текст.
- Если `notify-send` или плеер недоступны, ошибка пишется в
  `$ZOT_HOME/logs/ext-notifier.log`.

## Лицензия

MIT
