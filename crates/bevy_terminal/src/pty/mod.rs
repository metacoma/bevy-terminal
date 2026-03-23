//! PTY backend management: terminal process spawning, event bridging, and lifecycle cleanup.

pub mod bridge;
pub mod event_listener;

use std::collections::HashMap;
use std::thread::JoinHandle;

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg, State};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::Term;
use alacritty_terminal::tty;
use bevy::prelude::*;
use crossbeam_channel::Receiver;
use std::sync::Arc;

use crate::components::*;
use crate::events::SpawnTerminal;

use event_listener::BevyEventListener;

// ## Cross-platform PTY support
//
// This module relies on `alacritty_terminal::tty` which abstracts platform
// differences internally:
//
// - **Linux**: Uses rustix-openpty for POSIX PTY allocation.
// - **macOS**: Uses POSIX PTY (similar to Linux). The default shell is
//   `/bin/zsh` (resolved by `alacritty_terminal::tty::Shell::default()`).
//   Signal handling (SIGINT, SIGTSTP, etc.) is identical to Linux.
// - **Windows**: Uses ConPTY (Console Pseudo Terminal). The default shell is
//   `cmd.exe` or `powershell.exe` (resolved by `Shell::default()`). The
//   `escape_args` field in `tty::Options` is Windows-only and gated with
//   `#[cfg(target_os = "windows")]`.
//
// When `TerminalConfig::shell` is `None`, the platform default is used.
// Environment variables are passed as a `HashMap<String, String>` which works
// on all platforms (PATH separator differences are handled by the OS).

/// State for a single PTY-backed terminal session.
///
/// Each instance owns the terminal emulator state (behind a [`FairMutex`] for
/// concurrent access), a channel sender for writing to the PTY, a receiver for
/// PTY events, and the event loop thread handle.
pub struct TerminalBackend {
    /// The alacritty terminal emulator state, shared with the event loop thread.
    pub term: Arc<FairMutex<Term<BevyEventListener>>>,
    /// Sender for writing input bytes and control messages to the PTY event loop.
    pub sender: EventLoopSender,
    /// Receiver for terminal events (title changes, bell, child exit, etc.).
    pub event_rx: Receiver<alacritty_terminal::event::Event>,
    /// Handle to the PTY event loop thread; `None` after cleanup.
    pub event_loop_handle: Option<JoinHandle<(EventLoop<tty::Pty, BevyEventListener>, State)>>,
    /// Whether this backend's child process is still running.
    pub alive: bool,
}

/// Resource that manages all active [`TerminalBackend`] instances, keyed by a
/// monotonically increasing `u64` identifier.
#[derive(Resource, Default)]
pub struct TerminalInstances {
    backends: HashMap<u64, TerminalBackend>,
    next_id: u64,
}

impl TerminalInstances {
    /// Insert a backend and return its assigned unique ID.
    pub fn insert(&mut self, backend: TerminalBackend) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.backends.insert(id, backend);
        id
    }

    /// Look up a backend by ID.
    pub fn get(&self, id: u64) -> Option<&TerminalBackend> {
        self.backends.get(&id)
    }

    /// Look up a backend mutably by ID.
    pub fn get_mut(&mut self, id: u64) -> Option<&mut TerminalBackend> {
        self.backends.get_mut(&id)
    }

    /// Remove and return a backend by ID, or `None` if not found.
    pub fn remove(&mut self, id: u64) -> Option<TerminalBackend> {
        self.backends.remove(&id)
    }

    /// Iterate over all backends as `(id, backend)` pairs.
    pub fn iter(&self) -> impl Iterator<Item = (&u64, &TerminalBackend)> {
        self.backends.iter()
    }

    /// Iterate mutably over all backends as `(id, backend)` pairs.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&u64, &mut TerminalBackend)> {
        self.backends.iter_mut()
    }
}

/// System that reads [`SpawnTerminal`] messages and creates a PTY backend + Bevy entity
/// for each request. Skips gracefully if PTY creation or event loop spawning fails.
pub fn spawn_terminal_system(
    mut messages: MessageReader<SpawnTerminal>,
    mut instances: ResMut<TerminalInstances>,
    mut commands: Commands,
    atlas: Option<Res<crate::render::atlas::GlyphAtlas>>,
) {
    for msg in messages.read() {
        let config = &msg.config;

        // 1. Create crossbeam channel for events.
        let (event_tx, event_rx) = crossbeam_channel::bounded(256);

        // 2. Create event listener.
        let event_listener = BevyEventListener::new(event_tx);

        // 3. Determine shell.
        let shell = config
            .shell
            .as_ref()
            .map(|s| tty::Shell::new(s.clone(), Vec::new()));

        // 4. Build PTY options.
        let pty_options = tty::Options {
            shell,
            working_directory: config
                .working_directory
                .clone()
                .or_else(|| std::env::current_dir().ok()),
            drain_on_exit: false,
            env: config.env.clone(),
            #[cfg(target_os = "windows")]
            escape_args: true,
        };

        // 5. Build terminal config.
        let term_config = alacritty_terminal::term::Config {
            scrolling_history: config.scrollback_lines as usize,
            ..Default::default()
        };

        // 6. Build window size.
        let window_size = WindowSize {
            num_lines: config.rows as u16,
            num_cols: config.cols as u16,
            cell_width: 8,
            cell_height: 16,
        };

        // 7. Create Term (use newtype wrapper to satisfy Dimensions trait).
        let term_size = TermSize {
            screen_lines: config.rows as usize,
            columns: config.cols as usize,
        };
        let term = Term::new(term_config, &term_size, event_listener.clone());
        let term = Arc::new(FairMutex::new(term));

        // 8. Create PTY.
        let pty = match tty::new(&pty_options, window_size, 0) {
            Ok(pty) => pty,
            Err(e) => {
                log::error!("Failed to create PTY: {e}");
                continue;
            }
        };

        // 9. Create EventLoop.
        let event_loop = match EventLoop::new(
            term.clone(),
            event_listener,
            pty,
            pty_options.drain_on_exit,
            false,
        ) {
            Ok(el) => el,
            Err(e) => {
                log::error!("Failed to create event loop: {e}");
                continue;
            }
        };

        // 10. Get sender for writing to PTY.
        let sender = event_loop.channel();

        // 11. Spawn the event loop thread.
        let handle = event_loop.spawn();

        // 12. Create backend and insert.
        let backend = TerminalBackend {
            term,
            sender,
            event_rx,
            event_loop_handle: Some(handle),
            alive: true,
        };
        let backend_id = instances.insert(backend);
        log::info!(
            "Spawned terminal backend {} ({}x{})",
            backend_id,
            config.cols,
            config.rows
        );

        // 13. Spawn Bevy entity.
        let (cell_width, cell_height) = atlas
            .as_ref()
            .map(|a| (a.metrics.cell_width, a.metrics.cell_height))
            .unwrap_or((8.0, 16.0));
        commands.spawn((
            Terminal,
            TerminalDimensions {
                cols: config.cols,
                rows: config.rows,
                cell_width,
                cell_height,
            },
            TerminalBackendId(backend_id),
            TerminalDirty,
            TerminalCellData::default(),
            TerminalThemeData(config.theme.clone()),
            Transform::from_translation(msg.position),
        ));
    }
}

/// System that despawns terminal entities marked [`TerminalExited`], signals PTY
/// shutdown, and cleans up the backend from [`TerminalInstances`].
pub fn terminal_cleanup_system(
    query: Query<(Entity, &TerminalBackendId, Option<&TerminalBorder>), With<TerminalExited>>,
    mut instances: ResMut<TerminalInstances>,
    mut commands: Commands,
) {
    for (entity, backend_id, border) in query.iter() {
        if let Some(mut backend) = instances.remove(backend_id.0) {
            // Signal shutdown by sending Msg::Shutdown via the sender.
            let _ = backend.sender.send(Msg::Shutdown);
            // Check if the event loop thread finished (possibly via panic).
            if let Some(handle) = backend.event_loop_handle.take() {
                if handle.is_finished() {
                    match handle.join() {
                        Ok(_) => {}
                        Err(panic_payload) => {
                            let msg = panic_payload
                                .downcast_ref::<String>()
                                .map(|s| s.as_str())
                                .or_else(|| panic_payload.downcast_ref::<&str>().copied())
                                .unwrap_or("unknown panic");
                            log::error!(
                                "Terminal backend {} event loop panicked: {}",
                                backend_id.0,
                                msg
                            );
                        }
                    }
                }
                // If not finished, drop the handle; the thread will exit after shutdown.
            }
            log::info!("Terminal backend {} cleaned up", backend_id.0);
        }
        // Despawn the border entity if it exists.
        if let Some(border) = border {
            commands.entity(border.0).despawn();
        }
        // Despawn the terminal entity itself.
        commands.entity(entity).despawn();
    }
}

/// Local newtype to implement `Dimensions` for `Term::new()`.
struct TermSize {
    screen_lines: usize,
    columns: usize,
}

impl alacritty_terminal::grid::Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        self.screen_lines
    }

    fn screen_lines(&self) -> usize {
        self.screen_lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}
