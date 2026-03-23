# Changelog

## 0.1.0 (unreleased)

### Added
- Terminal emulation via alacritty_terminal backend
- Single-draw-call GPU rendering with custom WGSL fragment shader
- 2D (`Material2d`) and 3D (`Material` / PBR) rendering pipelines
- Glyph atlas with cosmic-text rasterization and dynamic growth
- Keyboard input with platform-specific shortcuts (Cmd on macOS, Ctrl+Shift on Linux/Windows)
- Mouse text selection and scroll-back
- Focus management (click-to-focus, Ctrl+Tab cycling, auto-focus)
- OSC 52 clipboard integration
- Terminal resize propagation
- Configurable color themes and font size
- Multi-terminal support with per-terminal PTY backends
- Feature flags: `default_font`, `clipboard`, `trace_io`, `serde`
- Cross-platform: Linux, macOS, Windows (ConPTY)

### Bevy Compatibility

| bevy_terminal | bevy |
|---------------|------|
| 0.1           | 0.18 |
