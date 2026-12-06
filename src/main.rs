mod config;
mod notifier;

use config::Config;
use notifier::{Action, Notifier};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

const EXTENSION_NAME: &str = "notify";
const COMMAND_NAME: &str = "notify";
const PANEL_ID: &str = "notify-settings";
const ROW_TEST: usize = 2;
const ROW_COUNT: usize = 3;

struct App {
    config: Config,
    config_path: PathBuf,
    notifier: Notifier,
    selected: usize,
    last_assistant: String,
}

impl App {
    fn new() -> Self {
        let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let config_path = dir.join("config.json");

        Self {
            config: Config::load(&config_path),
            config_path,
            notifier: Notifier::spawn(),
            selected: 0,
            last_assistant: String::new(),
        }
    }

    fn set_data_dir(&mut self, dir: &Path) {
        let config_path = dir.join("config.json");
        if config_path == self.config_path {
            return;
        }

        self.config_path = config_path;
        self.config = Config::load(&self.config_path);
    }

    fn panel(&self) -> Value {
        json!({
            "id": PANEL_ID,
            "title": "Notify",
            "lines": self.panel_lines(),
            "footer": "up/down: select · enter: toggle · t: test · esc: close",
        })
    }

    fn panel_frame(&self) -> Value {
        json!({
            "type": "panel_render",
            "panel_id": PANEL_ID,
            "title": "Notify",
            "lines": self.panel_lines(),
            "footer": "up/down: select · enter: toggle · t: test · esc: close",
        })
    }

    fn panel_lines(&self) -> Vec<String> {
        vec![
            format!(
                "{} Desktop notifications: {}",
                self.marker(0),
                on_off(self.config.desktop)
            ),
            format!("{} Sound: {}", self.marker(1), on_off(self.config.sound)),
            format!("{} Send test notification", self.marker(ROW_TEST)),
        ]
    }

    fn marker(&self, row: usize) -> &'static str {
        if row == self.selected {
            ">"
        } else {
            " "
        }
    }

    fn move_selection(&mut self, delta: isize) {
        self.selected = (self.selected as isize + delta).rem_euclid(ROW_COUNT as isize) as usize;
    }

    fn activate_selected(&mut self) {
        match self.selected {
            0 => self.config.desktop = !self.config.desktop,
            1 => self.config.sound = !self.config.sound,
            _ => {
                self.send_test();
                return;
            }
        }

        if let Err(err) = self.config.save(&self.config_path) {
            notifier::log(&format!("failed to save config: {err}"));
        }
    }

    fn send_test(&self) -> bool {
        if !self.config.desktop && !self.config.sound {
            return false;
        }

        self.notifier.send(Action {
            desktop: self.config.desktop,
            sound: self.config.sound,
            summary: "zot test notification".into(),
            body: "Desktop notifications and sound are working.".into(),
            icon: "dialog-information",
            urgency: "normal",
        });
        true
    }

    fn handle_event(&mut self, frame: &Value) {
        match frame["event"].as_str().unwrap_or_default() {
            "assistant_message" => {
                if let Some(text) = frame["text"].as_str() {
                    self.last_assistant = text.to_owned();
                }
            }
            "turn_end" => {
                let text = std::mem::take(&mut self.last_assistant);
                let stop = frame["stop"].as_str().unwrap_or_default();
                let failed = frame
                    .get("error")
                    .and_then(Value::as_str)
                    .is_some_and(|error| !error.is_empty());

                if stop == "end" && !failed {
                    self.notify_finished(&text);
                }
            }
            "tool_confirmation_requested" => {
                let tool = frame["tool_name"].as_str().unwrap_or("tool");
                let preview = frame["tool_preview"].as_str().unwrap_or_default();
                self.notify_approval(tool, preview);
            }
            "session_end" => {
                self.last_assistant.clear();
            }
            _ => {}
        }
    }

    fn notify_finished(&self, text: &str) {
        if !self.config.desktop && !self.config.sound {
            return;
        }

        let body = if text.trim().is_empty() {
            "Turn finished.".to_owned()
        } else {
            notifier::summarize(text)
        };

        self.notifier.send(Action {
            desktop: self.config.desktop,
            sound: self.config.sound,
            summary: "zot finished".into(),
            body,
            icon: "dialog-information",
            urgency: "normal",
        });
    }

    fn notify_approval(&self, tool: &str, preview: &str) {
        if !self.config.desktop && !self.config.sound {
            return;
        }

        let body = if preview.trim().is_empty() {
            format!("Approve {tool}?")
        } else {
            format!("{tool}: {}", notifier::summarize(preview))
        };

        self.notifier.send(Action {
            desktop: self.config.desktop,
            sound: self.config.sound,
            summary: "zot needs approval".into(),
            body,
            icon: "dialog-warning",
            // Cinnamon ignores suppress-sound for critical notifications.
            urgency: "normal",
        });
    }
}

fn on_off(enabled: bool) -> &'static str {
    if enabled {
        "on"
    } else {
        "off"
    }
}

fn send(output: &mut impl Write, frame: &Value) -> io::Result<()> {
    writeln!(output, "{frame}")?;
    output.flush()
}

fn handle_command(app: &mut App, frame: &Value) -> Value {
    let id = frame["id"].clone();
    let args = frame["args"].as_str().unwrap_or_default().trim();

    if args.eq_ignore_ascii_case("test") {
        let message = if app.send_test() {
            "Test notification sent."
        } else {
            "Both desktop notifications and sound are disabled."
        };
        return json!({
            "type": "command_response",
            "id": id,
            "action": "display",
            "display": message,
        });
    }

    json!({
        "type": "command_response",
        "id": id,
        "action": "open_panel",
        "open_panel": app.panel(),
    })
}

fn main() {
    if let Err(err) = run() {
        notifier::log(&format!("fatal: {err}"));
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut output = stdout.lock();
    let mut app = App::new();
    let mut line = String::new();

    send(
        &mut output,
        &json!({
            "type": "hello",
            "name": EXTENSION_NAME,
            "version": env!("CARGO_PKG_VERSION"),
            "capabilities": ["commands", "events", "panels"],
        }),
    )?;

    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            break;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let frame: Value = match serde_json::from_str(trimmed) {
            Ok(frame) => frame,
            Err(err) => {
                notifier::log(&format!("ignoring invalid frame: {err}"));
                continue;
            }
        };

        match frame["type"].as_str().unwrap_or_default() {
            "hello_ack" => {
                if let Some(dir) = frame
                    .get("data_dir")
                    .or_else(|| frame.get("extension_dir"))
                    .and_then(Value::as_str)
                {
                    app.set_data_dir(Path::new(dir));
                }

                send(
                    &mut output,
                    &json!({
                        "type": "subscribe",
                        "events": ["assistant_message", "turn_end", "tool_confirmation_requested"],
                    }),
                )?;
                send(
                    &mut output,
                    &json!({
                        "type": "register_command",
                        "name": COMMAND_NAME,
                        "description": "configure desktop notifications and sound",
                    }),
                )?;
                send(&mut output, &json!({"type": "ready"}))?;
            }
            "event" => app.handle_event(&frame),
            "command_invoked" => {
                let response = handle_command(&mut app, &frame);
                send(&mut output, &response)?;
            }
            "panel_key" => {
                if frame["panel_id"].as_str() != Some(PANEL_ID) {
                    continue;
                }

                match frame["key"].as_str().unwrap_or_default() {
                    "up" => {
                        app.move_selection(-1);
                        send(&mut output, &app.panel_frame())?;
                    }
                    "down" => {
                        app.move_selection(1);
                        send(&mut output, &app.panel_frame())?;
                    }
                    "enter" => {
                        app.activate_selected();
                        send(&mut output, &app.panel_frame())?;
                    }
                    "rune" if matches!(frame["text"].as_str(), Some("t" | "T")) => {
                        app.send_test();
                        send(&mut output, &app.panel_frame())?;
                    }
                    _ => {}
                }
            }
            "panel_close" => {
                if frame["panel_id"].as_str() == Some(PANEL_ID) {
                    app.selected = 0;
                }
            }
            "shutdown" => {
                send(&mut output, &json!({"type": "shutdown_ack"}))?;
                break;
            }
            _ => {}
        }
    }

    Ok(())
}
