use std::sync::atomic::{AtomicI32, Ordering};

use crate::config::CONFIG;

static ONLINE_PLAYERS: AtomicI32 = AtomicI32::new(0);

pub struct PlayerSlot;

impl PlayerSlot {
    pub fn acquire() -> Option<Self> {
        ONLINE_PLAYERS
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |online| (online < CONFIG.max_players).then_some(online + 1))
            .ok()
            .map(|_| PlayerSlot)
    }

    pub fn online() -> i32 {
        ONLINE_PLAYERS.load(Ordering::SeqCst)
    }
}

impl Drop for PlayerSlot {
    fn drop(&mut self) {
        ONLINE_PLAYERS.fetch_sub(1, Ordering::SeqCst);
    }
}