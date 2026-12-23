//! How much the scripts may send, as they share the game's own connection with laps and session
//! states.

use std::time::Instant;

/// What all scripts together may send to one other side: this much at once, and as much again per
/// second.
const RATE: f64 = 16.0 * 1024.0;
/// What every packet counts on top of its size, as the game sends as much around it. So many small
/// ones can't cost more than a few large ones.
pub const PER_PACKET: usize = 32;
/// What the server takes from a player at once. Far more than he may send at once, as what an outage
/// has held up comes all together. The server drops a player who is silent for 100 seconds, so an
/// honest hook never gets here, and a changed one still can't send more than the rate for long.
const MOST_AT_ONCE: f64 = 110.0 * RATE;

/// What a server may hold and play in a player's game goes on top of that, at a quarter of the rate.
const ACTS_RATE: f64 = RATE / 4.0;
/// What a player's hook takes of it at once, for the same reason.
const MOST_ACTS_AT_ONCE: f64 = 110.0 * ACTS_RATE;

/// Counts what goes one way.
#[derive(Debug)]
pub struct Limit {
    rate: f64,
    most_at_once: f64,
    /// What has been sent and not been worn off by the time since
    used: f64,
    last: Option<Instant>,
}

impl Limit {
    /// For what this side sends.
    pub fn sending() -> Self {
        Self::new(RATE, RATE)
    }

    /// For what a player sends, whose hook may be a changed one.
    pub fn receiving() -> Self {
        Self::new(RATE, MOST_AT_ONCE)
    }

    /// For what a server sends a player of what it does there.
    pub fn sending_acts() -> Self {
        Self::new(ACTS_RATE, ACTS_RATE)
    }

    /// For what a player's hook takes of it, as the server may be a changed one.
    pub fn receiving_acts() -> Self {
        Self::new(ACTS_RATE, MOST_ACTS_AT_ONCE)
    }

    fn new(rate: f64, most_at_once: f64) -> Self {
        Self {
            rate,
            most_at_once,
            used: 0.0,
            last: None,
        }
    }

    fn used(&self, now: Instant) -> f64 {
        let elapsed = self.last.map_or(0.0, |last| {
            now.saturating_duration_since(last).as_secs_f64()
        });
        (self.used - elapsed * self.rate).max(0.0)
    }

    /// Whether a packet of this size may go now.
    pub fn has_room(&self, now: Instant, size: usize) -> bool {
        self.used(now) + (size + PER_PACKET) as f64 <= self.most_at_once
    }

    /// Counts a packet, if there is room for it.
    pub fn take(&mut self, now: Instant, size: usize) -> bool {
        let has_room = self.has_room(now, size);
        if has_room {
            self.used = self.used(now) + (size + PER_PACKET) as f64;
            self.last = Some(now);
        }
        has_room
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Counts as 1 KiB
    const SIZE: usize = 992;

    /// Tries to send 1 KiB every 10 ms, and returns how many went.
    fn try_for(limit: &mut Limit, start: Instant, seconds: u64) -> usize {
        (0..seconds * 100)
            .filter(|step| limit.take(start + Duration::from_millis(step * 10), SIZE))
            .count()
    }

    #[test]
    fn sixteen_kib_go_at_once_and_then_each_second() {
        let mut limit = Limit::sending();
        let start = Instant::now();
        assert_eq!((0..20).filter(|_| limit.take(start, SIZE)).count(), 16);
        assert!(!limit.has_room(start, 1));
        let next = start + Duration::from_secs(1);
        assert_eq!((0..20).filter(|_| limit.take(next, SIZE)).count(), 16);
    }

    #[test]
    fn many_small_packets_count_too() {
        let mut limit = Limit::sending();
        let start = Instant::now();
        assert_eq!((0..999).filter(|_| limit.take(start, 0)).count(), 512);
    }

    #[test]
    fn a_long_rest_does_not_add_up() {
        let mut limit = Limit::sending();
        let start = Instant::now();
        limit.take(start, 16 * 1024 - PER_PACKET);
        let later = start + Duration::from_secs(60);
        assert_eq!((0..99).filter(|_| limit.take(later, SIZE)).count(), 16);
    }

    #[test]
    fn what_was_refused_does_not_count() {
        let mut limit = Limit::sending();
        let start = Instant::now();
        // 16 at the start and 16 per second
        assert!((174..=176).contains(&try_for(&mut limit, start, 10)));
    }

    #[test]
    fn what_the_longest_outage_has_held_up_is_taken() {
        let (mut sending, mut receiving) = (Limit::sending(), Limit::receiving());
        let start = Instant::now();
        let sent = try_for(&mut sending, start, 100);
        let arrival = start + Duration::from_secs(100);
        assert!((0..sent).all(|_| receiving.take(arrival, SIZE)));
        // But not everything
        assert!((0..1000).any(|_| !receiving.take(arrival, SIZE)));
    }

    #[test]
    fn a_clock_that_goes_back_gives_nothing() {
        let mut limit = Limit::sending();
        let start = Instant::now() + Duration::from_secs(10);
        limit.take(start, 16 * 1024 - PER_PACKET);
        assert!(!limit.has_room(start - Duration::from_secs(5), 1));
    }
}
