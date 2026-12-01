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

### Changed
- Ported to Bevy 0.20.1:
  - Shaders migrated from naga_oil `#import` WGSL to WESL (`.wesl`)
  - WESL imports and material bind-group constants updated for 0.20
  - `ShaderBuffer::set_data` replaced with `clear` + `extend`
  - Terminal colors now converted from sRGB to linear in the shader, so
    output matches the configured theme under Bevy's color pipeline
- Ported to Bevy 0.19:
  - `ShaderStorageBuffer` renamed to `ShaderBuffer` (`GpuShaderBuffer` rename included)
  - `Assets::get_mut` now returns `AssetMut`, so mutable asset borrows are explicit
  - `DirectionalLight`/`PointLight::shadows_enabled` renamed to `shadow_maps_enabled` in the demo
  - `TextFont::font_size` now uses `FontSize` in the demo

### Bevy Compatibility

| bevy_terminal | bevy |
|---------------|------|
| 0.1           | 0.20.1 |
