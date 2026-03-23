use bevy::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;

/// Configuration for a terminal instance.
///
/// ## Platform defaults
///
/// When `shell` is `None`, `alacritty_terminal` selects the platform default:
/// - **Linux**: `$SHELL` or `/bin/bash`
/// - **macOS**: `$SHELL` or `/bin/zsh`
/// - **Windows**: `cmd.exe` (or `powershell.exe` depending on alacritty version)
///
/// The `env` map is passed to the child process. PATH separator differences
/// (`:` on Unix, `;` on Windows) are handled by the OS, not by this config.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TerminalConfig {
    pub shell: Option<String>,
    pub working_directory: Option<PathBuf>,
    pub env: HashMap<String, String>,
    pub scrollback_lines: u32,
    pub cols: u32,
    pub rows: u32,
    pub theme: TerminalTheme,
    pub font_size: f32,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            shell: None,
            working_directory: None,
            env: HashMap::new(),
            scrollback_lines: 10_000,
            cols: 80,
            rows: 24,
            theme: TerminalTheme::default(),
            font_size: 14.0,
        }
    }
}

/// Default config resource, used when SpawnTerminal doesn't specify one.
#[derive(Resource, Debug, Clone, Default)]
pub struct DefaultTerminalConfig(pub TerminalConfig);

/// Terminal color theme.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TerminalTheme {
    /// The 16 ANSI colors: 0-7 normal, 8-15 bright
    pub ansi_colors: [[u8; 3]; 16],
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor_color: [u8; 3],
    pub selection_bg: [u8; 4],
}

impl Default for TerminalTheme {
    fn default() -> Self {
        Self {
            ansi_colors: [
                [0x1d, 0x1f, 0x21], // 0  black
                [0xcc, 0x66, 0x66], // 1  red
                [0xb5, 0xbd, 0x68], // 2  green
                [0xf0, 0xc6, 0x74], // 3  yellow
                [0x81, 0xa2, 0xbe], // 4  blue
                [0xb2, 0x94, 0xbb], // 5  magenta
                [0x8a, 0xbe, 0xb7], // 6  cyan
                [0xc5, 0xc8, 0xc6], // 7  white
                [0x96, 0x98, 0x96], // 8  bright black
                [0xcc, 0x66, 0x66], // 9  bright red
                [0xb5, 0xbd, 0x68], // 10 bright green
                [0xf0, 0xc6, 0x74], // 11 bright yellow
                [0x81, 0xa2, 0xbe], // 12 bright blue
                [0xb2, 0x94, 0xbb], // 13 bright magenta
                [0x8a, 0xbe, 0xb7], // 14 bright cyan
                [0xff, 0xff, 0xff], // 15 bright white
            ],
            foreground: [0xc5, 0xc8, 0xc6],
            background: [0x1d, 0x1f, 0x21],
            cursor_color: [0xc5, 0xc8, 0xc6],
            selection_bg: [0x81, 0xa2, 0xbe, 0x66],
        }
    }
}
