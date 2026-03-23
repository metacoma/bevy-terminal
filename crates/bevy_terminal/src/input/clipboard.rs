use bevy::prelude::*;

use crate::events::TerminalEvent;

/// System that handles OSC 52 clipboard events from the terminal backend.
///
/// When a program running in the terminal uses the OSC 52 escape sequence to
/// store text in the clipboard, this system writes that text to the system
/// clipboard via arboard.
pub fn clipboard_event_system(mut events: MessageReader<TerminalEvent>) {
    #[cfg(feature = "clipboard")]
    for event in events.read() {
        if let TerminalEvent::ClipboardStore { text, .. } = event {
            match arboard::Clipboard::new() {
                Ok(mut clipboard) => {
                    if let Err(e) = clipboard.set_text(text) {
                        log::warn!("Failed to set clipboard text: {e}");
                    }
                }
                Err(e) => {
                    log::warn!("Failed to open clipboard: {e}");
                }
            }
        }
    }
    // Drain events when clipboard feature is disabled to avoid accumulation.
    #[cfg(not(feature = "clipboard"))]
    for _ in events.read() {}
}
