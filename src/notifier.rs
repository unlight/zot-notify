//! Desktop notification worker backed by the `notify-send` command.

use std::process::Command;
use std::sync::mpsc::{self, Sender};
use std::thread;

// Keep notification bodies short enough to remain readable.
const MAX_BODY_CHARS: usize = 180;

/// One desktop notification request queued for the worker thread.
pub struct Action {
  /// Whether the desktop may play its configured notification sound.
  pub sound: bool,
  /// Notification title and body.
  pub summary: String,
  pub body: String,
  /// Freedesktop icon name and urgency level.
  pub icon: &'static str,
  pub urgency: &'static str,
}

/// Handle used by the protocol loop to enqueue notification requests.
pub struct Notifier {
  tx: Sender<Action>,
}

impl Notifier {
  /// Starts the worker thread and returns its channel sender.
  /// Keeping `notify-send` off the protocol loop prevents input stalls.
  pub fn spawn() -> Self {
    let (tx, rx) = mpsc::channel::<Action>();
    let spawned = thread::Builder::new()
      .name("zot-notify".into())
      .spawn(move || {
        while let Ok(action) = rx.recv() {
          show_desktop(&action);
        }
      });

    if let Err(err) = spawned {
      log(&format!("failed to start notification worker: {err}"));
    }

    Self { tx }
  }

  /// Queues a notification; failures are logged instead of breaking the protocol.
  pub fn send(&self, action: Action) {
    if self.tx.send(action).is_err() {
      log("notification worker is not running");
    }
  }
}

/// Runs `notify-send` and logs any failure to the extension log.
fn show_desktop(action: &Action) {
  let result = desktop_command(action)
    .arg(&action.summary)
    .arg(&action.body)
    .status();

  match result {
    Ok(status) if status.success() => {}
    Ok(status) => log(&format!("notify-send exited with {status}")),
    Err(err) => log(&format!("failed to run notify-send: {err}")),
  }
}

/// Builds the `notify-send` command, including the optional sound hint.
fn desktop_command(action: &Action) -> Command {
  let mut command = Command::new("notify-send");
  command
    .arg("--app-name=zot")
    .arg(format!("--icon={}", action.icon))
    .arg(format!("--urgency={}", action.urgency))
    .arg("--expire-time=8000");

  // Some freedesktop notification daemons honor this hint, others ignore it.
  if !action.sound {
    command.arg("--hint=boolean:suppress-sound:true");
  }

  command
}

/// Collapses whitespace and truncates text for a notification body.
pub fn summarize(text: &str) -> String {
  let mut result = String::new();
  let mut pending_space = false;

  for ch in text.chars() {
    if ch.is_whitespace() {
      pending_space = !result.is_empty();
      continue;
    }
    if pending_space {
      result.push(' ');
      pending_space = false;
    }
    result.push(ch);
  }

  truncate(&result, MAX_BODY_CHARS)
}

/// Truncates by Unicode characters so multi-byte text is never split.
fn truncate(text: &str, max_chars: usize) -> String {
  if text.chars().count() <= max_chars {
    return text.to_owned();
  }

  let mut result: String = text.chars().take(max_chars.saturating_sub(1)).collect();
  result.push('…');
  result
}

/// Writes diagnostics to stderr, which zot captures in `ext-notify.log`.
pub fn log(message: &str) {
  eprintln!("[notify] {message}");
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Builds a minimal action for command-line argument tests.
  fn action(sound: bool) -> Action {
    Action {
      sound,
      summary: "zot finished".into(),
      body: "done".into(),
      icon: "dialog-information",
      urgency: "normal",
    }
  }

  /// Returns the notify-send arguments produced for a sound setting.
  fn args_for(sound: bool) -> Vec<String> {
    desktop_command(&action(sound))
      .get_args()
      .map(|arg| arg.to_string_lossy().into_owned())
      .collect()
  }

  #[test]
  fn sound_off_asks_desktop_to_stay_silent() {
    let args = args_for(false);

    assert!(args.contains(&"--hint=boolean:suppress-sound:true".to_owned()));
  }

  #[test]
  fn sound_on_uses_desktop_notification_sound() {
    let args = args_for(true);

    assert!(!args.iter().any(|arg| arg.contains("suppress-sound")));
  }

  #[test]
  fn summarize_collapses_whitespace() {
    assert_eq!(
      summarize("  first\n\nsecond\t third  "),
      "first second third"
    );
  }

  #[test]
  fn summarize_truncates_long_text() {
    let text = "a".repeat(MAX_BODY_CHARS + 10);
    let summary = summarize(&text);

    assert_eq!(summary.chars().count(), MAX_BODY_CHARS);
    assert!(summary.ends_with('…'));
  }

  #[test]
  fn summarize_keeps_unicode_intact() {
    let text = "привет ".repeat(40);
    let summary = summarize(&text);

    assert!(summary.chars().count() <= MAX_BODY_CHARS);
    assert!(summary.starts_with("привет"));
  }
}
