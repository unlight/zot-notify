//! zot extension entry point for the `notify` command.
//!
//! Flow: send `hello`, wait for `hello_ack`, register events and the slash
//! command, then handle lifecycle events, panel keys, and shutdown.

mod config;
mod notifier;

use config::Config;
use notifier::{Action, Notifier};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

// The extension name and command must match extension.json.
const EXTENSION_NAME: &str = "notify";
const COMMAND_NAME: &str = "notify";
// The panel id must stay stable while the panel is open.
const PANEL_ID: &str = "notify-settings";
// Rows in the /notify settings panel.
const ROW_TEST: usize = 2;
const ROW_COUNT: usize = 3;

/// Per-session state: settings, notification worker, panel cursor, and the
/// latest assistant text used for the finished-turn notification.
struct App {
  config: Config,
  config_path: PathBuf,
  notifier: Notifier,
  selected: usize,
  last_assistant: String,
}

impl App {
  /// Creates the app state and starts the notification worker.
  /// The config path starts at the process cwd and may be overridden by hello_ack.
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

  /// Switches config storage to zot's data_dir when it differs from cwd.
  fn set_data_dir(&mut self, dir: &Path) {
    let config_path = dir.join("config.json");
    if config_path == self.config_path {
      return;
    }

    self.config_path = config_path;
    self.config = Config::load(&self.config_path);
  }

  /// Builds the open_panel payload returned by `/notify`.
  fn panel(&self) -> Value {
    json!({
        "id": PANEL_ID,
        "title": "Notify",
        "lines": self.panel_lines(),
        "footer": "up/down: select · enter: toggle · t: test · esc: close",
    })
  }

  /// Builds a redraw frame for an already open panel.
  fn panel_frame(&self) -> Value {
    json!({
        "type": "panel_render",
        "panel_id": PANEL_ID,
        "title": "Notify",
        "lines": self.panel_lines(),
        "footer": "up/down: select · enter: toggle · t: test · esc: close",
    })
  }

  /// Renders panel rows; `marker` shows the selected row.
  fn panel_lines(&self) -> Vec<String> {
    vec![
      format!(
        "{} Desktop notifications: {}",
        self.marker(0),
        on_off(self.config.desktop)
      ),
      format!(
        "{} Notification sound: {}",
        self.marker(1),
        on_off(self.config.sound)
      ),
      format!("{} Send test notification", self.marker(ROW_TEST)),
    ]
  }

  /// Returns the cursor marker for a panel row.
  fn marker(&self, row: usize) -> &'static str {
    if row == self.selected {
      ">"
    } else {
      " "
    }
  }

  /// Moves the panel cursor with wrap-around.
  fn move_selection(&mut self, delta: isize) {
    self.selected = (self.selected as isize + delta).rem_euclid(ROW_COUNT as isize) as usize;
  }

  /// Toggles the selected setting or sends a test notification.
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

  /// Queues a test notification; returns false when desktop alerts are off.
  fn send_test(&self) -> bool {
    if !self.config.desktop {
      return false;
    }

    self.notifier.send(Action {
      sound: self.config.sound,
      summary: "zot test notification".into(),
      body: "Native desktop notifications are working.".into(),
      icon: "dialog-information",
      urgency: "normal",
    });
    true
  }

  /// Handles the lifecycle events this extension subscribes to.
  fn handle_event(&mut self, frame: &Value) {
    match frame["event"].as_str().unwrap_or_default() {
      // Keep the latest visible assistant text for the final turn_end.
      "assistant_message" => {
        if let Some(text) = frame["text"].as_str() {
          self.last_assistant = text.to_owned();
        }
      }
      // Notify only on a normal finish, not on tool-use steps or errors.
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
      // Do not leak a previous reply into the next session.
      "session_end" => {
        self.last_assistant.clear();
      }
      _ => {}
    }
  }

  /// Sends the finished-turn notification with a short body preview.
  fn notify_finished(&self, text: &str) {
    if !self.config.desktop {
      return;
    }

    // A turn can end without visible assistant text.
    let body = if text.trim().is_empty() {
      "Turn finished.".to_owned()
    } else {
      notifier::summarize(text)
    };

    self.notifier.send(Action {
      sound: self.config.sound,
      summary: "zot finished".into(),
      body,
      icon: "dialog-information",
      urgency: "normal",
    });
  }

  /// Sends a notification for an interactive tool approval request.
  fn notify_approval(&self, tool: &str, preview: &str) {
    if !self.config.desktop {
      return;
    }

    let body = if preview.trim().is_empty() {
      format!("Approve {tool}?")
    } else {
      format!("{tool}: {}", notifier::summarize(preview))
    };

    self.notifier.send(Action {
      sound: self.config.sound,
      summary: "zot needs approval".into(),
      body,
      icon: "dialog-warning",
      // Some daemons ignore suppress-sound for critical notifications.
      urgency: "normal",
    });
  }
}

/// Formats a boolean for the settings panel.
fn on_off(enabled: bool) -> &'static str {
  if enabled {
    "on"
  } else {
    "off"
  }
}

/// Writes one JSON frame and flushes it so zot receives it immediately.
fn send(output: &mut impl Write, frame: &Value) -> io::Result<()> {
  writeln!(output, "{frame}")?;
  output.flush()
}

/// Handles `/notify` (open panel) and `/notify test` (send a test alert).
fn handle_command(app: &mut App, frame: &Value) -> Value {
  let id = frame["id"].clone();
  let args = frame["args"].as_str().unwrap_or_default().trim();

  if args.eq_ignore_ascii_case("test") {
    let message = if app.send_test() {
      "Test notification sent."
    } else {
      "Desktop notifications are disabled; notification sound requires them."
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

/// Process entry point. Protocol work happens in `run`.
fn main() {
  if let Err(err) = run() {
    notifier::log(&format!("fatal: {err}"));
    std::process::exit(1);
  }
}

/// Runs the zot protocol loop until stdin closes or zot sends shutdown.
fn run() -> Result<(), Box<dyn std::error::Error>> {
  let stdin = io::stdin();
  let mut input = stdin.lock();
  let stdout = io::stdout();
  let mut output = stdout.lock();
  let mut app = App::new();
  let mut line = String::new();

  // The first frame must be hello; zot sends hello_ack in response.
  send(
    &mut output,
    &json!({
        "type": "hello",
        "name": EXTENSION_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "capabilities": ["commands", "events", "panels"],
    }),
  )?;

  // Every line is one JSON object; unknown frame types are ignored.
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
      // zot confirms the handshake and reports where extension state lives.
      "hello_ack" => {
        if let Some(dir) = frame
          .get("data_dir")
          .or_else(|| frame.get("extension_dir"))
          .and_then(Value::as_str)
        {
          app.set_data_dir(Path::new(dir));
        }

        // Observe only the events needed for finished-turn and approval alerts.
        send(
          &mut output,
          &json!({
              "type": "subscribe",
              "events": ["assistant_message", "turn_end", "tool_confirmation_requested"],
          }),
        )?;
        // Register the slash command, then mark initial registration complete.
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
      // Keyboard input is delivered only while our panel is focused.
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
      // Forget transient panel state when zot closes the panel.
      "panel_close" => {
        if frame["panel_id"].as_str() == Some(PANEL_ID) {
          app.selected = 0;
        }
      }
      // Acknowledge shutdown so zot can exit without killing the process.
      "shutdown" => {
        send(&mut output, &json!({"type": "shutdown_ack"}))?;
        break;
      }
      _ => {}
    }
  }

  Ok(())
}
