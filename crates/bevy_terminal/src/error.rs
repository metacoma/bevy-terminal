/// Errors that can occur in the terminal plugin.
#[derive(Debug, thiserror::Error)]
pub enum TerminalError {
    #[error("failed to create PTY: {0}")]
    PtyCreation(String),

    #[error("failed to spawn event loop thread: {0}")]
    EventLoopSpawn(String),

    #[error("terminal backend not found: id={0}")]
    BackendNotFound(u64),

    #[error("glyph rasterization failed for char '{0}': {1}")]
    GlyphRasterization(char, String),

    #[error("font loading failed: {0}")]
    FontLoad(String),
}
