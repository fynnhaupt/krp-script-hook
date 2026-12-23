//! Puts together what comes in parts from the other side, whose hook can be a changed one. So it
//! holds one thing at a time, takes room only for what has really come, and gives up on what
//! doesn't go on.

use std::time::{Duration, Instant};

use crate::channel::{Kind, PART, Packet};

/// How long the next part may take. The server drops a player who is silent for 100 seconds, and what
/// waits on the other side sends a part every second or two, so an honest hook never gets here.
const PATIENCE: Duration = Duration::from_secs(120);

/// What is still coming.
#[derive(Debug)]
struct Incoming {
    kind: Kind,
    script: String,
    name: String,
    /// All of it
    size: usize,
    data: Vec<u8>,
    /// When the last part came
    last: Instant,
}

/// The unfinished thing from one other side.
#[derive(Debug, Default)]
pub struct Inbox(Option<Incoming>);

impl Inbox {
    /// Something in parts begins. Nothing is left of what was not finished: in between, its script
    /// has stopped on the other side.
    pub fn start(&mut self, now: Instant, kind: Kind, script: String, name: String, size: usize) {
        self.0 = Some(Incoming {
            kind,
            script,
            name,
            size,
            data: vec![],
            last: now,
        });
    }

    /// Takes the next part, and returns the whole if this was the last one, as if it had come in one
    /// packet. A part of a wrong size ends it, and one that belongs to nothing is dropped.
    pub fn part(&mut self, now: Instant, data: &[u8]) -> Option<Packet> {
        let mut incoming = self.0.take()?;
        let left = incoming.size - incoming.data.len();
        if data.len() != left.min(PART) {
            return None;
        }
        incoming.data.extend(data);
        incoming.last = now;
        if data.len() < left {
            self.0 = Some(incoming);
            return None;
        }
        let Incoming {
            kind,
            script,
            name,
            data,
            ..
        } = incoming;
        Some(Packet::small(kind, script, name, data))
    }

    /// Drops what isn't finished: something of it is missing.
    pub fn clear(&mut self) {
        self.0 = None;
    }

    /// Drops what isn't finished if it is for this script.
    pub fn forget(&mut self, script: &str) {
        self.0.take_if(|incoming| incoming.script == script);
    }

    /// Drops what doesn't go on.
    pub fn expire(&mut self, now: Instant) {
        self.0
            .take_if(|incoming| now.saturating_duration_since(incoming.last) > PATIENCE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn begin(inbox: &mut Inbox, size: usize) {
        inbox.start(
            Instant::now(),
            Kind::Message,
            "radio".into(),
            "map".into(),
            size,
        );
    }

    fn part(inbox: &mut Inbox, size: usize) -> Option<usize> {
        match inbox.part(Instant::now(), &vec![1; size])? {
            Packet::Message { data, .. } => Some(data.len()),
            packet => panic!("{packet:?}"),
        }
    }

    #[test]
    fn the_whole_comes_with_the_last_part() {
        let mut inbox = Inbox::default();
        begin(&mut inbox, 2000);
        assert_eq!(part(&mut inbox, 960), None);
        assert_eq!(part(&mut inbox, 960), None);
        assert_eq!(part(&mut inbox, 80), Some(2000));
        // Once
        assert_eq!(part(&mut inbox, 80), None);
    }

    #[test]
    fn parts_of_nothing_are_dropped() {
        let mut inbox = Inbox::default();
        assert!((0..1000).all(|_| part(&mut inbox, 960).is_none()));
        assert!(inbox.0.is_none());
    }

    #[test]
    fn a_part_of_a_wrong_size_ends_it() {
        for wrong in [1, 80, 959] {
            let mut inbox = Inbox::default();
            begin(&mut inbox, 2000);
            assert_eq!(part(&mut inbox, wrong), None);
            assert!(inbox.0.is_none(), "{wrong}");
        }
        let mut inbox = Inbox::default();
        begin(&mut inbox, 1000);
        part(&mut inbox, 960);
        // More than is left
        assert_eq!(part(&mut inbox, 41), None);
        assert!(inbox.0.is_none());
    }

    #[test]
    fn a_beginning_takes_no_room_and_leaves_nothing_of_the_last_one() {
        let mut inbox = Inbox::default();
        for _ in 0..1000 {
            begin(&mut inbox, 262_144);
            part(&mut inbox, 960);
        }
        let room = inbox.0.as_ref().map(|incoming| incoming.data.capacity());
        assert!(room.is_some_and(|room| room < 4000), "{room:?}");
    }

    #[test]
    fn what_does_not_go_on_is_given_up_but_not_what_an_outage_holds_up() {
        let start = Instant::now();
        let mut inbox = Inbox::default();
        begin(&mut inbox, 2000);
        inbox.expire(start + Duration::from_secs(100));
        assert!(inbox.0.is_some());
        inbox.expire(start + Duration::from_secs(130));
        assert!(inbox.0.is_none());
    }

    #[test]
    fn only_what_is_for_the_stopped_script_is_dropped() {
        let mut inbox = Inbox::default();
        begin(&mut inbox, 1000);
        inbox.forget("horn");
        assert!(inbox.0.is_some());
        inbox.forget("radio");
        assert!(inbox.0.is_none());
    }
}
