# bevy_terminal

A Bevy plugin for embedding fully functional terminal emulators as entities in 2D or 3D scenes.

Powered by [alacritty_terminal](https://crates.io/crates/alacritty_terminal) for VT100/xterm emulation and a custom WGSL shader for single-draw-call GPU rendering.

## Features

- **Single-draw-call rendering** -- each terminal is one quad with a fragment shader that reads packed cell data from a `ShaderStorageBuffer`
- **2D and 3D modes** -- `Material2d` for UI overlays, `Material` (PBR) for in-world terminals
- **Cross-platform PTY** -- Linux, macOS, and Windows (ConPTY) via alacritty_terminal
- **Glyph atlas** -- cosmic-text rasterization with dynamic growth and 4 font variants (regular, bold, italic, bold-italic)
- **Full input handling** -- keyboard translation, mouse text selection, scroll-back, clipboard integration
- **Multi-terminal** -- spawn any number of independent terminal sessions as Bevy entities
- **Focus management** -- click-to-focus, Ctrl+Tab cycling, auto-focus on spawn
- **Configurable themes** -- 16 ANSI colors, cursor color, selection overlay, background

## Quick Start

Add the dependency:

```toml
[dependencies]
bevy_terminal = "0.1"
```

Spawn a terminal:

```rust
use bevy::prelude::*;
use bevy_terminal::{BevyTerminalPlugin, SpawnTerminal};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(BevyTerminalPlugin)
        .add_systems(Startup, setup)
        .run();
}

fn setup(mut commands: Commands, mut writer: MessageWriter<SpawnTerminal>) {
    commands.spawn(Camera2d);
    writer.write(SpawnTerminal::default());
}
```

## Configuration

Customize terminals via `SpawnTerminal` and `TerminalConfig`:

```rust
use bevy_terminal::{SpawnTerminal, TerminalConfig, TerminalTheme};

writer.write(SpawnTerminal {
    config: TerminalConfig {
        cols: 120,
        rows: 40,
        font_size: 16.0,
        shell: Some("/bin/zsh".into()),
        theme: TerminalTheme::default(),
        ..Default::default()
    },
    ..Default::default()
});
```

Set a default config for all terminals:

```rust
use bevy_terminal::DefaultTerminalConfig;

app.insert_resource(DefaultTerminalConfig(TerminalConfig {
    font_size: 14.0,
    ..Default::default()
}));
```

## Architecture

```
SpawnTerminal message
  --> spawn_terminal_system: creates PTY + event loop thread + Bevy entity
  --> BevyEventListener bridges alacritty events via crossbeam channel
  --> drain_terminal_events_system: polls events, emits TerminalEvent messages
  --> extract_terminal_state_system: locks Term once/frame, packs cells into TerminalCellData
  --> sync_terminal_to_gpu: uploads PackedCell buffer to SSBO
  --> terminal.wgsl: fragment shader renders all cells in one draw call
```

Each terminal entity carries: `Terminal`, `TerminalBackendId`, `TerminalDimensions`, `TerminalCellData`, `TerminalThemeData`, and a `Material2d` or `Material` mesh.

## Feature Flags

| Flag | Default | Description |
|------|---------|-------------|
| `default_font` | yes | Bundles JetBrains Mono font; disable to reduce binary size and use system fonts |
| `clipboard` | yes | System clipboard integration via arboard (copy/paste) |
| `trace_io` | no | Enables `trace`-level logging of PTY I/O bytes |
| `serde` | no | Adds `Serialize`/`Deserialize` derives to config types |

```toml
# Use only system fonts, no clipboard:
bevy_terminal = { version = "0.1", default-features = false }

# Enable serde support:
bevy_terminal = { version = "0.1", features = ["serde"] }
```

## Platform Support

| Platform | PTY Backend | Status |
|----------|-------------|--------|
| Linux | POSIX PTY (rustix-openpty) | Tested |
| macOS | POSIX PTY | Expected to work |
| Windows | ConPTY | Expected to work |

## Bevy Compatibility

| bevy_terminal | bevy |
|---------------|------|
| 0.1 | 0.18 |

## License

This project is licensed under the [Unlicense](LICENSE).
