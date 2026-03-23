use alacritty_terminal::event_loop::Msg;
use alacritty_terminal::term::TermMode;
use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;

use crate::components::{TerminalBackendId, TerminalFocused};
use crate::events::TerminalInput;
use crate::pty::TerminalInstances;

use super::focus::is_ctrl_tab;

/// Check whether the key event constitutes a copy shortcut on the current platform.
/// macOS: Cmd+C or Ctrl+Shift+C. Linux/Windows: Ctrl+Shift+C.
#[cfg(target_os = "macos")]
fn is_copy_shortcut(keys: &ButtonInput<KeyCode>, key: &Key) -> bool {
    let super_key = keys.pressed(KeyCode::SuperLeft) || keys.pressed(KeyCode::SuperRight);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);

    if let Key::Character(s) = key {
        if s.as_str().eq_ignore_ascii_case("c") {
            return super_key || (ctrl && shift);
        }
    }
    false
}

#[cfg(not(target_os = "macos"))]
fn is_copy_shortcut(keys: &ButtonInput<KeyCode>, key: &Key) -> bool {
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if ctrl && shift
        && let Key::Character(s) = key {
            return s.as_str().eq_ignore_ascii_case("c");
        }
    false
}

/// Check whether the key event constitutes a paste shortcut on the current platform.
/// macOS: Cmd+V or Ctrl+Shift+V. Linux/Windows: Ctrl+Shift+V.
#[cfg(target_os = "macos")]
fn is_paste_shortcut(keys: &ButtonInput<KeyCode>, key: &Key) -> bool {
    let super_key = keys.pressed(KeyCode::SuperLeft) || keys.pressed(KeyCode::SuperRight);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);

    if let Key::Character(s) = key {
        if s.as_str().eq_ignore_ascii_case("v") {
            return super_key || (ctrl && shift);
        }
    }
    false
}

#[cfg(not(target_os = "macos"))]
fn is_paste_shortcut(keys: &ButtonInput<KeyCode>, key: &Key) -> bool {
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if ctrl && shift
        && let Key::Character(s) = key {
            return s.as_str().eq_ignore_ascii_case("v");
        }
    false
}

#[cfg(feature = "clipboard")]
/// Copy the focused terminal's current selection to the system clipboard.
fn handle_copy(backend: &crate::pty::TerminalBackend) {
    let text = backend
        .term
        .try_lock_unfair()
        .and_then(|term| term.selection_to_string());

    if let Some(text) = text {
        match arboard::Clipboard::new() {
            Ok(mut clipboard) => {
                if let Err(e) = clipboard.set_text(&text) {
                    log::warn!("Failed to copy to clipboard: {e}");
                }
            }
            Err(e) => {
                log::warn!("Failed to open clipboard for copy: {e}");
            }
        }
    }
}

#[cfg(not(feature = "clipboard"))]
fn handle_copy(_backend: &crate::pty::TerminalBackend) {}

#[cfg(feature = "clipboard")]
/// Paste from the system clipboard into the focused terminal's PTY.
fn handle_paste(backend: &crate::pty::TerminalBackend, mode: TermMode) {
    let text = match arboard::Clipboard::new() {
        Ok(mut clipboard) => match clipboard.get_text() {
            Ok(text) => text,
            Err(e) => {
                log::warn!("Failed to read clipboard: {e}");
                return;
            }
        },
        Err(e) => {
            log::warn!("Failed to open clipboard for paste: {e}");
            return;
        }
    };

    if text.is_empty() {
        return;
    }

    let bytes: Vec<u8> = if mode.contains(TermMode::BRACKETED_PASTE) {
        let mut buf = Vec::with_capacity(text.len() + 12);
        buf.extend_from_slice(b"\x1b[200~");
        buf.extend_from_slice(text.as_bytes());
        buf.extend_from_slice(b"\x1b[201~");
        buf
    } else {
        text.into_bytes()
    };

    if let Err(e) = backend.sender.send(Msg::Input(bytes.into())) {
        log::debug!("Failed to send paste input to PTY: {e}");
    }
}

#[cfg(not(feature = "clipboard"))]
fn handle_paste(_backend: &crate::pty::TerminalBackend, _mode: TermMode) {}

/// System that reads Bevy keyboard events and forwards them to the focused terminal's PTY.
///
/// Platform-specific copy/paste shortcuts (Cmd+C/V on macOS, Ctrl+Shift+C/V on
/// Linux/Windows) are intercepted and handled directly rather than forwarded to the PTY.
pub fn keyboard_input_system(
    mut key_events: MessageReader<KeyboardInput>,
    query: Query<&TerminalBackendId, With<TerminalFocused>>,
    instances: Res<TerminalInstances>,
    keys: Res<ButtonInput<KeyCode>>,
    mut terminal_input_writer: MessageWriter<TerminalInput>,
) {
    // If Ctrl+Tab was consumed for focus cycling, drain all key events this frame.
    if is_ctrl_tab(&keys) {
        for _ in key_events.read() {}
        return;
    }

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
    let alt = keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);

    for event in key_events.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }

        // Intercept platform-specific copy/paste shortcuts.
        if is_copy_shortcut(&keys, &event.logical_key) {
            handle_copy(backend);
            continue;
        }
        if is_paste_shortcut(&keys, &event.logical_key) {
            handle_paste(backend, mode);
            continue;
        }

        let bytes = key_to_bytes(&event.logical_key, mode, ctrl, alt, shift);
        if bytes.is_empty() {
            continue;
        }

        #[cfg(feature = "trace_io")]
        log::trace!("PTY write: backend={} bytes={:02x?}", backend_id.0, &bytes);

        if let Err(e) = backend.sender.send(Msg::Input(bytes.clone().into())) {
            log::debug!("Failed to send key input to PTY: {e}");
        }

        terminal_input_writer.write(TerminalInput {
            backend_id: backend_id.0,
            bytes,
        });
    }
}

/// Compute the xterm modifier parameter for combined modifier keys.
/// Returns 0 when no modifiers are active (meaning no modifier parameter should be added).
fn modifier_param(shift: bool, alt: bool, ctrl: bool) -> u8 {
    let val = 1 + (shift as u8) + ((alt as u8) << 1) + ((ctrl as u8) << 2);
    if val == 1 { 0 } else { val }
}

/// Convert a Bevy logical key to the byte sequence the terminal expects.
fn key_to_bytes(key: &Key, mode: TermMode, ctrl: bool, alt: bool, shift: bool) -> Vec<u8> {
    let app_cursor = mode.contains(TermMode::APP_CURSOR);
    let modp = modifier_param(shift, alt, ctrl);

    // Ctrl+letter: generate control codes 0x01-0x1A.
    if ctrl
        && let Key::Character(s) = key
    {
            let ch = s.as_str();
            if ch.len() == 1 {
                let c = ch.as_bytes()[0];
                if c.is_ascii_lowercase() {
                    let mut result = vec![c - b'a' + 1];
                    if alt {
                        result.insert(0, 0x1b);
                    }
                    return result;
                }
                if c.is_ascii_uppercase() {
                    let mut result = vec![c - b'A' + 1];
                    if alt {
                        result.insert(0, 0x1b);
                    }
                    return result;
                }
                let code = match c {
                    b'[' | b'{' => Some(0x1bu8),
                    b']' | b'}' => Some(0x1d),
                    b'\\' | b'|' => Some(0x1c),
                    b'_' => Some(0x1f),
                    b'@' | b' ' => Some(0x00),
                    _ => None,
                };
                if let Some(code) = code {
                    let mut result = vec![code];
                    if alt {
                        result.insert(0, 0x1b);
                    }
                    return result;
                }
                return Vec::new();
            }
        }

    // Shift+Tab -> backtab (ESC[Z).
    if shift && matches!(key, Key::Tab) {
        return b"\x1b[Z".to_vec();
    }

    // Special keys with modifier parameters (xterm format).
    // Arrow keys with modifiers: ESC[1;{mod}{letter}
    if modp > 0 {
        let special = match key {
            Key::ArrowUp => Some(("1", "A")),
            Key::ArrowDown => Some(("1", "B")),
            Key::ArrowRight => Some(("1", "C")),
            Key::ArrowLeft => Some(("1", "D")),
            Key::Home => Some(("1", "H")),
            Key::End => Some(("1", "F")),
            _ => None,
        };
        if let Some((code, suffix)) = special {
            return format!("\x1b[{};{}{}", code, modp, suffix).into_bytes();
        }

        // F1-F4 with modifiers: ESC[1;{mod}P/Q/R/S
        let f1_4 = match key {
            Key::F1 => Some("P"),
            Key::F2 => Some("Q"),
            Key::F3 => Some("R"),
            Key::F4 => Some("S"),
            _ => None,
        };
        if let Some(suffix) = f1_4 {
            return format!("\x1b[1;{}{}", modp, suffix).into_bytes();
        }

        // F5-F12, PageUp/Down, Insert, Delete with modifiers: ESC[{code};{mod}~
        let tilde_code = match key {
            Key::F5 => Some("15"),
            Key::F6 => Some("17"),
            Key::F7 => Some("18"),
            Key::F8 => Some("19"),
            Key::F9 => Some("20"),
            Key::F10 => Some("21"),
            Key::F11 => Some("23"),
            Key::F12 => Some("24"),
            Key::PageUp => Some("5"),
            Key::PageDown => Some("6"),
            Key::Insert => Some("2"),
            Key::Delete => Some("3"),
            _ => None,
        };
        if let Some(code) = tilde_code {
            return format!("\x1b[{};{}~", code, modp).into_bytes();
        }
    }

    // Alt modifier for character keys: prepend ESC byte.
    if alt
        && let Key::Character(s) = key
    {
        let mut result = vec![0x1b];
        result.extend_from_slice(s.as_str().as_bytes());
        return result;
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

/// Wrap text with bracketed paste sequences when BRACKETED_PASTE mode is active.
pub fn wrap_bracketed_paste(text: &[u8], mode: TermMode) -> Vec<u8> {
    if mode.contains(TermMode::BRACKETED_PASTE) {
        let mut result = Vec::with_capacity(text.len() + 12);
        result.extend_from_slice(b"\x1b[200~");
        result.extend_from_slice(text);
        result.extend_from_slice(b"\x1b[201~");
        result
    } else {
        text.to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_mode() -> TermMode {
        TermMode::empty()
    }

    fn app_cursor_mode() -> TermMode {
        TermMode::APP_CURSOR
    }

    // --- Ctrl modifier ---

    #[test]
    fn ctrl_c_sends_etx() {
        let result = key_to_bytes(&Key::Character("c".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x03]);
    }

    #[test]
    fn ctrl_d_sends_eot() {
        let result = key_to_bytes(&Key::Character("d".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x04]);
    }

    #[test]
    fn ctrl_a_sends_soh() {
        let result = key_to_bytes(&Key::Character("a".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x01]);
    }

    #[test]
    fn ctrl_z_sends_sub() {
        let result = key_to_bytes(&Key::Character("z".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x1a]);
    }

    // --- Alt modifier ---

    #[test]
    fn alt_a_prepends_esc() {
        let result = key_to_bytes(&Key::Character("a".into()), no_mode(), false, true, false);
        assert_eq!(result, vec![0x1b, b'a']);
    }

    #[test]
    fn alt_b_prepends_esc() {
        let result = key_to_bytes(&Key::Character("b".into()), no_mode(), false, true, false);
        assert_eq!(result, vec![0x1b, b'b']);
    }

    #[test]
    fn alt_f_prepends_esc() {
        let result = key_to_bytes(&Key::Character("f".into()), no_mode(), false, true, false);
        assert_eq!(result, vec![0x1b, b'f']);
    }

    // --- Ctrl+Alt combined ---

    #[test]
    fn ctrl_alt_a() {
        let result = key_to_bytes(&Key::Character("a".into()), no_mode(), true, true, false);
        assert_eq!(result, vec![0x1b, 0x01]); // ESC + Ctrl-A
    }

    // --- Shift+Tab ---

    #[test]
    fn shift_tab_sends_backtab() {
        let result = key_to_bytes(&Key::Tab, no_mode(), false, false, true);
        assert_eq!(result, b"\x1b[Z".to_vec());
    }

    // --- Arrow keys with modifiers ---

    #[test]
    fn shift_up_arrow() {
        let result = key_to_bytes(&Key::ArrowUp, no_mode(), false, false, true);
        assert_eq!(result, b"\x1b[1;2A".to_vec());
    }

    #[test]
    fn alt_up_arrow() {
        let result = key_to_bytes(&Key::ArrowUp, no_mode(), false, true, false);
        assert_eq!(result, b"\x1b[1;3A".to_vec());
    }

    #[test]
    fn ctrl_up_arrow() {
        let result = key_to_bytes(&Key::ArrowUp, no_mode(), true, false, false);
        assert_eq!(result, b"\x1b[1;5A".to_vec());
    }

    #[test]
    fn ctrl_shift_up_arrow() {
        let result = key_to_bytes(&Key::ArrowUp, no_mode(), true, false, true);
        assert_eq!(result, b"\x1b[1;6A".to_vec());
    }

    #[test]
    fn ctrl_alt_shift_up_arrow() {
        let result = key_to_bytes(&Key::ArrowUp, no_mode(), true, true, true);
        assert_eq!(result, b"\x1b[1;8A".to_vec());
    }

    #[test]
    fn shift_right_arrow() {
        let result = key_to_bytes(&Key::ArrowRight, no_mode(), false, false, true);
        assert_eq!(result, b"\x1b[1;2C".to_vec());
    }

    #[test]
    fn ctrl_left_arrow() {
        let result = key_to_bytes(&Key::ArrowLeft, no_mode(), true, false, false);
        assert_eq!(result, b"\x1b[1;5D".to_vec());
    }

    // --- Home/End with modifiers ---

    #[test]
    fn shift_home() {
        let result = key_to_bytes(&Key::Home, no_mode(), false, false, true);
        assert_eq!(result, b"\x1b[1;2H".to_vec());
    }

    #[test]
    fn ctrl_end() {
        let result = key_to_bytes(&Key::End, no_mode(), true, false, false);
        assert_eq!(result, b"\x1b[1;5F".to_vec());
    }

    // --- F-keys with modifiers ---

    #[test]
    fn shift_f5() {
        let result = key_to_bytes(&Key::F5, no_mode(), false, false, true);
        assert_eq!(result, b"\x1b[15;2~".to_vec());
    }

    #[test]
    fn ctrl_f1() {
        let result = key_to_bytes(&Key::F1, no_mode(), true, false, false);
        assert_eq!(result, b"\x1b[1;5P".to_vec());
    }

    // --- Plain keys (no modifiers) ---

    #[test]
    fn plain_arrow_up() {
        let result = key_to_bytes(&Key::ArrowUp, no_mode(), false, false, false);
        assert_eq!(result, b"\x1b[A".to_vec());
    }

    #[test]
    fn arrow_up_app_cursor() {
        let result = key_to_bytes(&Key::ArrowUp, app_cursor_mode(), false, false, false);
        assert_eq!(result, b"\x1bOA".to_vec());
    }

    #[test]
    fn plain_tab() {
        let result = key_to_bytes(&Key::Tab, no_mode(), false, false, false);
        assert_eq!(result, b"\t".to_vec());
    }

    #[test]
    fn plain_enter() {
        let result = key_to_bytes(&Key::Enter, no_mode(), false, false, false);
        assert_eq!(result, b"\r".to_vec());
    }

    #[test]
    fn plain_character() {
        let result = key_to_bytes(&Key::Character("x".into()), no_mode(), false, false, false);
        assert_eq!(result, b"x".to_vec());
    }

    // --- Delete/Insert/PageUp/PageDown with modifiers ---

    #[test]
    fn shift_delete() {
        let result = key_to_bytes(&Key::Delete, no_mode(), false, false, true);
        assert_eq!(result, b"\x1b[3;2~".to_vec());
    }

    #[test]
    fn ctrl_page_up() {
        let result = key_to_bytes(&Key::PageUp, no_mode(), true, false, false);
        assert_eq!(result, b"\x1b[5;5~".to_vec());
    }

    // --- Bracketed paste ---

    #[test]
    fn bracketed_paste_wraps_text() {
        let mode = TermMode::BRACKETED_PASTE;
        let text = b"hello world";
        let result = wrap_bracketed_paste(text, mode);
        assert_eq!(result, b"\x1b[200~hello world\x1b[201~".to_vec());
    }

    #[test]
    fn no_bracketed_paste_passes_through() {
        let mode = TermMode::empty();
        let text = b"hello world";
        let result = wrap_bracketed_paste(text, mode);
        assert_eq!(result, b"hello world".to_vec());
    }

    #[test]
    fn bracketed_paste_empty_text() {
        let mode = TermMode::BRACKETED_PASTE;
        let text = b"";
        let result = wrap_bracketed_paste(text, mode);
        assert_eq!(result, b"\x1b[200~\x1b[201~".to_vec());
    }

    #[test]
    fn bracketed_paste_multiline() {
        let mode = TermMode::BRACKETED_PASTE;
        let text = b"line1\nline2\nline3";
        let result = wrap_bracketed_paste(text, mode);
        let expected = b"\x1b[200~line1\nline2\nline3\x1b[201~";
        assert_eq!(result, expected.to_vec());
    }

    // --- Ctrl+special characters ---

    #[test]
    fn ctrl_bracket_sends_esc() {
        let result = key_to_bytes(&Key::Character("[".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x1b]);
    }

    #[test]
    fn ctrl_close_bracket_sends_gs() {
        let result = key_to_bytes(&Key::Character("]".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x1d]);
    }

    #[test]
    fn ctrl_backslash_sends_fs() {
        let result = key_to_bytes(&Key::Character("\\".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x1c]);
    }

    #[test]
    fn ctrl_underscore_sends_us() {
        let result = key_to_bytes(&Key::Character("_".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x1f]);
    }

    #[test]
    fn ctrl_at_sends_nul() {
        let result = key_to_bytes(&Key::Character("@".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x00]);
    }

    #[test]
    fn ctrl_space_sends_nul() {
        let result = key_to_bytes(&Key::Character(" ".into()), no_mode(), true, false, false);
        assert_eq!(result, vec![0x00]);
    }

    // --- Home/End in app cursor mode ---

    #[test]
    fn home_app_cursor() {
        let result = key_to_bytes(&Key::Home, app_cursor_mode(), false, false, false);
        assert_eq!(result, b"\x1bOH".to_vec());
    }

    #[test]
    fn end_app_cursor() {
        let result = key_to_bytes(&Key::End, app_cursor_mode(), false, false, false);
        assert_eq!(result, b"\x1bOF".to_vec());
    }

    #[test]
    fn home_normal_mode() {
        let result = key_to_bytes(&Key::Home, no_mode(), false, false, false);
        assert_eq!(result, b"\x1b[H".to_vec());
    }

    #[test]
    fn end_normal_mode() {
        let result = key_to_bytes(&Key::End, no_mode(), false, false, false);
        assert_eq!(result, b"\x1b[F".to_vec());
    }

    // --- F11 plain ---

    #[test]
    fn plain_f11() {
        let result = key_to_bytes(&Key::F11, no_mode(), false, false, false);
        assert_eq!(result, b"\x1b[23~".to_vec());
    }
}
