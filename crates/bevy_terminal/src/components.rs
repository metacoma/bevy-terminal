use bevy::prelude::*;

/// Marker component for terminal entities.
#[derive(Component, Debug, Default)]
pub struct Terminal;

/// Terminal grid dimensions in cells and pixels.
#[derive(Component, Debug, Clone)]
pub struct TerminalDimensions {
    pub cols: u32,
    pub rows: u32,
    pub cell_width: f32,
    pub cell_height: f32,
}

impl Default for TerminalDimensions {
    fn default() -> Self {
        Self {
            cols: 80,
            rows: 24,
            cell_width: 8.0,
            cell_height: 16.0,
        }
    }
}

/// Marker: this terminal has keyboard focus.
#[derive(Component, Debug, Default)]
pub struct TerminalFocused;

/// OSC-set terminal title.
#[derive(Component, Debug, Default, Clone)]
pub struct TerminalTitle(pub String);

/// Marker: terminal content changed since last GPU sync.
#[derive(Component, Debug, Default)]
pub struct TerminalDirty;

/// Links an entity to its TerminalBackend in the TerminalInstances resource.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TerminalBackendId(pub u64);

/// Marker: the terminal's child process has exited.
#[derive(Component, Debug)]
pub struct TerminalExited {
    pub status: Option<i32>,
}

/// Marker: this terminal uses 3D rendering (Mesh3d + TerminalMaterial3d)
/// instead of the default 2D pipeline.
#[derive(Component, Debug, Default)]
pub struct Terminal3d;

/// Links a border entity to its terminal entity.
#[derive(Component, Debug)]
pub struct TerminalBorder(pub Entity);

/// Theme data component attached to each terminal entity.
#[derive(Component, Debug, Clone)]
pub struct TerminalThemeData(pub crate::config::TerminalTheme);


/// CPU-side extracted cell data, ready for GPU packing.
/// Stored as a component to decouple extraction from rendering.
#[derive(Component, Debug, Default)]
pub struct TerminalCellData {
    pub cells: Vec<crate::render::cell_buffer::PackedCell>,
    pub cursor_col: i32,
    pub cursor_row: i32,
    pub cursor_style: u32,
}
