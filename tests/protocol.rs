use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn read_frame(reader: &mut BufReader<impl std::io::Read>) -> Value {
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    serde_json::from_str(line.trim()).unwrap()
}

fn send_frame(writer: &mut impl Write, frame: Value) {
    writeln!(writer, "{frame}").unwrap();
    writer.flush().unwrap();
}

#[test]
fn handshake_panel_and_shutdown() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let data_dir = std::env::temp_dir().join(format!("zot-notify-protocol-{nanos}"));
    fs::create_dir_all(&data_dir).unwrap();
    fs::write(
        data_dir.join("config.json"),
        r#"{"desktop":false,"sound":false}"#,
    )
    .unwrap();

    let binary = std::env::var("CARGO_BIN_EXE_zot-notify").unwrap();
    let mut child = Command::new(binary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    let hello = read_frame(&mut stdout);
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["name"], "notifier");

    send_frame(
        &mut stdin,
        json!({
            "type": "hello_ack",
            "protocol_version": 1,
            "extension_dir": data_dir,
            "data_dir": data_dir,
        }),
    );

    assert_eq!(read_frame(&mut stdout)["type"], "subscribe");
    assert_eq!(read_frame(&mut stdout)["type"], "register_command");
    assert_eq!(read_frame(&mut stdout)["type"], "ready");

    send_frame(
        &mut stdin,
        json!({"type": "command_invoked", "id": "cmd-1", "name": "notifier", "args": ""}),
    );

    let response = read_frame(&mut stdout);
    assert_eq!(response["type"], "command_response");
    assert_eq!(response["action"], "open_panel");
    assert_eq!(response["open_panel"]["id"], "notifier-settings");

    send_frame(
        &mut stdin,
        json!({"type": "panel_key", "panel_id": "notifier-settings", "key": "down"}),
    );

    let panel = read_frame(&mut stdout);
    assert_eq!(panel["type"], "panel_render");
    assert_eq!(panel["lines"][1], "> Sound: off");
    assert_eq!(panel["lines"][0], "  Desktop notifications: off");

    send_frame(&mut stdin, json!({"type": "shutdown"}));
    assert_eq!(read_frame(&mut stdout)["type"], "shutdown_ack");

    let status = child.wait().unwrap();
    assert!(status.success());

    fs::remove_dir_all(&data_dir).unwrap();
}
