use alacritty_terminal::event::{Event, EventListener};
use crossbeam_channel::Sender;

/// Bridges [`alacritty_terminal`] events to the main Bevy thread via a bounded
/// crossbeam channel.
///
/// Implements [`EventListener`] so it can be passed to `Term::new()`. Events are
/// sent non-blocking; if the channel is full the event is silently dropped, since
/// the main thread will catch up by reading accumulated terminal state on the
/// next frame lock.
#[derive(Clone)]
pub struct BevyEventListener {
    sender: Sender<Event>,
}

impl BevyEventListener {
    /// Create a new listener that sends events to the given channel.
    pub fn new(sender: Sender<Event>) -> Self {
        Self { sender }
    }
}

impl EventListener for BevyEventListener {
    fn send_event(&self, event: Event) {
        // Never block the PTY event loop thread. If the bounded channel is full,
        // the event is dropped intentionally — the main thread will see the
        // accumulated terminal state on the next frame lock.
        let _ = self.sender.try_send(event);
    }
}
