use alacritty_terminal::event::{Event, EventListener};
use crossbeam_channel::Sender;

#[derive(Clone)]
pub struct BevyEventListener {
    sender: Sender<Event>,
}

impl BevyEventListener {
    pub fn new(sender: Sender<Event>) -> Self {
        Self { sender }
    }
}

impl EventListener for BevyEventListener {
    fn send_event(&self, event: Event) {
        // Never block; drop if the channel is full.
        let _ = self.sender.try_send(event);
    }
}
