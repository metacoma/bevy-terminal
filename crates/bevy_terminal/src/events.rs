use bevy::prelude::*;
use crate::config::TerminalConfig;

/// Message to request spawning a new terminal.
#[derive(Message, Debug)]
pub struct SpawnTerminal {
    pub config: TerminalConfig,
    pub position: Vec3,
}

impl Default for SpawnTerminal {
    fn default() -> Self {
        Self {
            config: TerminalConfig::default(),
            position: Vec3::ZERO,
        }
    }
}

/// Messages emitted by the terminal backend.
#[derive(Message, Debug, Clone)]
pub enum TerminalEvent {
    TitleChanged {
        backend_id: u64,
        title: String,
    },
    Bell {
        backend_id: u64,
    },
    ChildExited {
        backend_id: u64,
        status: Option<i32>,
    },
    ClipboardStore {
        backend_id: u64,
        text: String,
    },
    ClipboardLoad {
        backend_id: u64,
    },
    Wakeup {
        backend_id: u64,
    },
}

/// Event to write raw bytes to a terminal's PTY.
#[derive(Message, Debug)]
pub struct TerminalInput {
    pub backend_id: u64,
    pub bytes: Vec<u8>,
}
