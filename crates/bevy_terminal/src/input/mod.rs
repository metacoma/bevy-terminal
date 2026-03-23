//! Input handling: keyboard translation, mouse selection, clipboard integration, and focus management.

pub mod clipboard;
pub mod focus;
pub mod keys;
pub mod mouse;

pub use clipboard::clipboard_event_system;
pub use focus::{is_ctrl_tab, terminal_auto_focus_system, terminal_click_focus_system, terminal_cycle_focus_system};
pub use keys::keyboard_input_system;
pub use mouse::{mouse_scroll_system, mouse_selection_system, MouseSelectionState};
