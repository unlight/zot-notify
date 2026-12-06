# zot-notify

A [zot](https://github.com/patriceckhart/zot) extension for Linux Mint that shows
native desktop notifications when the model finishes a reply or zot needs tool
approval.

It is similar to [zot-notifier](https://github.com/patriceckhart/zot-notifier),
but adds visual notifications through `notify-send`. The desktop notification
daemon plays its configured sound; the extension does not run `paplay` or any
other audio player.

## What it does

- `turn_end` with `stop: "end"`: shows a "zot finished" notification with the
  beginning of the model reply.
- `tool_confirmation_requested`: shows a "zot needs approval" notification with
  the tool name and its preview.
- Skips intermediate tool-use steps, errors, and aborted turns.
- `/notify` opens the settings panel:
  - `up` / `down`: select a row;
  - `enter`: toggle notifications, toggle notification sound, or send a test;
  - `t`: send a test notification;
  - `esc`: close the panel.
- `/notify test`: send a test notification without opening the panel.

Settings are stored in `config.json` next to the extension:

```json
{
  "desktop": true,
  "sound": true
}
```

## How sound works

The extension never plays audio by itself. It only controls the notification
sound hint:

- `sound: true`: no `suppress-sound` hint, so the desktop uses its normal
  notification sound.
- `sound: false`: `notify-send` receives
  `--hint=boolean:suppress-sound:true`, so the notification is silent where the
  desktop supports the hint.

On Linux Mint with Cinnamon this is Cinnamon's notification sound. Other desktops
may play a different sound or no sound at all, depending on their settings and
notification daemon. Cinnamon ignores `suppress-sound` for critical
notifications, so the extension uses normal urgency for approval notifications.

## Requirements

- Linux Mint with Cinnamon, or another Linux desktop with freedesktop
  notifications.
- Rust and Cargo in `$PATH`.
- `notify-send` from the `libnotify-bin` package.

## Install

Install locally:

```bash
zot ext install /path/to/zot-notify
```

Or load it for one session without installing:

```bash
zot --ext /path/to/zot-notify
```

On the first run zot executes `cargo run --quiet --locked` and waits for Cargo
to build the extension. The first build can take a few seconds, so zot startup
waits for it. Later runs use incremental compilation.

The original `zot-notifier` registers `/notifier`, while this extension
registers `/notify`, so both can coexist.

## Development

zot starts the extension through `extension.json`:

```json
{
  "exec": "cargo",
  "args": ["run", "--quiet", "--locked"]
}
```

Running `cargo run` manually without zot prints the `hello` frame to stdout and
then exits on stdin EOF. This is expected: the zot protocol uses stdin/stdout.

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

After editing the extension, run `/reload-ext` in zot or restart zot.

## Files

| File | Purpose |
|---|---|
| `extension.json` | extension manifest |
| `src/main.rs` | zot protocol, events, and the `/notify` panel |
| `src/config.rs` | loading and saving settings |
| `src/notifier.rs` | `notify-send` invocation and text preparation |
| `config.json` | created after the first settings change |

## Limitations

- Linux only: notifications are sent through `notify-send`.
- The notification shows the beginning of the model reply, not the full text.
- Sound is controlled by the desktop notification daemon and depends on the
  user's desktop settings. If `Desktop notifications` is disabled, there is no
  notification and therefore no sound.
- If `notify-send` is unavailable, the error is written to
  `$ZOT_HOME/logs/ext-notify.log`.

## License

[MIT](https://opensource.org/licenses/MIT), Copyright (c) 2026
