use alacritty_terminal::event_loop::Msg;
use alacritty_terminal::term::TermMode;
use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;

use crate::components::{TerminalBackendId, TerminalFocused};
use crate::events::TerminalInput;
use crate::pty::TerminalInstances;

/// System that reads Bevy keyboard events and forwards them to the focused terminal's PTY.
pub fn keyboard_input_system(
    mut key_events: MessageReader<KeyboardInput>,
    query: Query<&TerminalBackendId, With<TerminalFocused>>,
    instances: Res<TerminalInstances>,
    keys: Res<ButtonInput<KeyCode>>,
    mut terminal_input_writer: MessageWriter<TerminalInput>,
) {
    let Ok(backend_id) = query.single() else {
        return;
    };

    let Some(backend) = instances.get(backend_id.0) else {
        return;
    };

    // Query terminal mode (application cursor, application keypad).
    let mode = backend
        .term
        .try_lock_unfair()
        .map(|term| *term.mode())
        .unwrap_or(TermMode::empty());

    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);

    for event in key_events.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }

        let bytes = key_to_bytes(&event.logical_key, mode, ctrl);
        if bytes.is_empty() {
            continue;
        }

        let _ = backend.sender.send(Msg::Input(bytes.clone().into()));

        terminal_input_writer.write(TerminalInput {
            backend_id: backend_id.0,
            bytes,
        });
    }
}

/// Convert a Bevy logical key to the byte sequence the terminal expects.
fn key_to_bytes(key: &Key, mode: TermMode, ctrl: bool) -> Vec<u8> {
    let app_cursor = mode.contains(TermMode::APP_CURSOR);

    // Ctrl+letter: generate control codes 0x01-0x1A.
    if ctrl {
        if let Key::Character(s) = key {
            let ch = s.as_str();
            if ch.len() == 1 {
                let c = ch.as_bytes()[0];
                if c.is_ascii_lowercase() {
                    return vec![c - b'a' + 1];
                }
                if c.is_ascii_uppercase() {
                    return vec![c - b'A' + 1];
                }
                return match c {
                    b'[' | b'{' => vec![0x1b],
                    b']' | b'}' => vec![0x1d],
                    b'\\' | b'|' => vec![0x1c],
                    b'_' => vec![0x1f],
                    b'@' | b' ' => vec![0x00],
                    _ => Vec::new(),
                };
            }
        }
    }

    match key {
        Key::Character(s) => s.as_str().as_bytes().to_vec(),
        Key::Space => b" ".to_vec(),
        Key::Enter => b"\r".to_vec(),
        Key::Tab => b"\t".to_vec(),
        Key::Backspace => b"\x7f".to_vec(),
        Key::Escape => b"\x1b".to_vec(),

        // Arrow keys: SS3 in app cursor mode, CSI in normal mode.
        Key::ArrowUp if app_cursor => b"\x1bOA".to_vec(),
        Key::ArrowDown if app_cursor => b"\x1bOB".to_vec(),
        Key::ArrowRight if app_cursor => b"\x1bOC".to_vec(),
        Key::ArrowLeft if app_cursor => b"\x1bOD".to_vec(),
        Key::ArrowUp => b"\x1b[A".to_vec(),
        Key::ArrowDown => b"\x1b[B".to_vec(),
        Key::ArrowRight => b"\x1b[C".to_vec(),
        Key::ArrowLeft => b"\x1b[D".to_vec(),

        // Home/End: SS3 in app cursor mode, CSI in normal mode.
        Key::Home if app_cursor => b"\x1bOH".to_vec(),
        Key::End if app_cursor => b"\x1bOF".to_vec(),
        Key::Home => b"\x1b[H".to_vec(),
        Key::End => b"\x1b[F".to_vec(),

        Key::PageUp => b"\x1b[5~".to_vec(),
        Key::PageDown => b"\x1b[6~".to_vec(),
        Key::Insert => b"\x1b[2~".to_vec(),
        Key::Delete => b"\x1b[3~".to_vec(),

        // Function keys: SS3 for F1-F4, CSI for F5+.
        Key::F1 => b"\x1bOP".to_vec(),
        Key::F2 => b"\x1bOQ".to_vec(),
        Key::F3 => b"\x1bOR".to_vec(),
        Key::F4 => b"\x1bOS".to_vec(),
        Key::F5 => b"\x1b[15~".to_vec(),
        Key::F6 => b"\x1b[17~".to_vec(),
        Key::F7 => b"\x1b[18~".to_vec(),
        Key::F8 => b"\x1b[19~".to_vec(),
        Key::F9 => b"\x1b[20~".to_vec(),
        Key::F10 => b"\x1b[21~".to_vec(),
        Key::F11 => b"\x1b[23~".to_vec(),
        Key::F12 => b"\x1b[24~".to_vec(),

        _ => Vec::new(),
    }
}
