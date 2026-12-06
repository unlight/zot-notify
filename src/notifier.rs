use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Sender};
use std::thread;

const MAX_BODY_CHARS: usize = 180;
const SOUND_FILES: &[&str] = &[
    "/usr/share/sounds/freedesktop/stereo/complete.oga",
    "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
    "/usr/share/sounds/freedesktop/stereo/bell.oga",
];

pub struct Action {
    pub desktop: bool,
    pub sound: bool,
    pub summary: String,
    pub body: String,
    pub icon: &'static str,
    pub urgency: &'static str,
}

pub struct Notifier {
    tx: Sender<Action>,
}

impl Notifier {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<Action>();
        let spawned = thread::Builder::new()
            .name("zot-notify".into())
            .spawn(move || {
                while let Ok(action) = rx.recv() {
                    run(action);
                }
            });

        if let Err(err) = spawned {
            log(&format!("failed to start notification worker: {err}"));
        }

        Self { tx }
    }

    pub fn send(&self, action: Action) {
        if !action.desktop && !action.sound {
            return;
        }
        if self.tx.send(action).is_err() {
            log("notification worker is not running");
        }
    }
}

fn run(action: Action) {
    if action.desktop {
        show_desktop(&action);
    }
    if action.sound {
        play_sound();
    }
}

fn show_desktop(action: &Action) {
    let result = Command::new("notify-send")
        .arg("--app-name=zot")
        .arg(format!("--icon={}", action.icon))
        .arg(format!("--urgency={}", action.urgency))
        .arg("--hint=boolean:suppress-sound:true")
        .arg("--expire-time=8000")
        .arg(&action.summary)
        .arg(&action.body)
        .status();

    match result {
        Ok(status) if status.success() => {}
        Ok(status) => log(&format!("notify-send exited with {status}")),
        Err(err) => log(&format!("failed to run notify-send: {err}")),
    }
}

fn play_sound() {
    for player in ["paplay", "pw-play"] {
        for path in SOUND_FILES {
            if Path::new(path).exists() && command_ok(player, &[path]) {
                return;
            }
        }
    }

    if command_ok("canberra-gtk-play", &["-i", "complete"]) {
        return;
    }

    log("no working sound player found (tried paplay, pw-play, canberra-gtk-play)");
}

fn command_ok(program: &str, args: &[&str]) -> bool {
    match Command::new(program).args(args).status() {
        Ok(status) => status.success(),
        Err(err) if err.kind() == ErrorKind::NotFound => false,
        Err(err) => {
            log(&format!("failed to run {program}: {err}"));
            false
        }
    }
}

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

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }

    let mut result: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    result.push('…');
    result
}

pub fn log(message: &str) {
    eprintln!("[notify] {message}");
}

#[cfg(test)]
mod tests {
    use super::*;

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
