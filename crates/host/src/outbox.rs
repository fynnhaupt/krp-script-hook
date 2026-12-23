//! What the scripts send to one other side. All of it shares one [`Limit`].
//!
//! A small message goes at once. What is too large for one packet waits, and so does shared state,
//! of which only the newest value counts. Whatever a script sends after something that waits, waits
//! behind it, so the order stays. Scripts take turns with what waits.

use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::channel::{Kind, MOST_DATA, MOST_PACKET, PART, Packet};
use crate::limit::{Limit, PER_PACKET};

/// What waits leaves this much of what may go at once to small messages.
const LEFT_FREE: usize = 8 * 1024;
/// After this time without a packet of what waits, small messages have to leave room for one. So
/// they can't hold up a large message for good.
const TURN: Duration = Duration::from_secs(1);
/// How much a script may have waiting: two of the largest messages. Each counts a bit more than its
/// data, so that many small ones aren't free.
const MOST_WAITING: usize = 520 * 1024;
const PER_MESSAGE: usize = 128;

/// What becomes of a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sending {
    /// The caller has to send it now
    Now,
    /// It goes later by itself
    Waits,
    /// It doesn't go: the script has sent too much
    Refused,
}

#[derive(Debug)]
enum Item {
    Message {
        name: String,
        data: Rc<[u8]>,
    },
    /// The value under this key, whatever it is when its turn comes
    State {
        key: String,
    },
}

/// What waits of one script. Never empty, but for the script whose [`Large`] is on its way.
#[derive(Debug)]
struct Queue {
    script: String,
    items: VecDeque<Item>,
    /// The keys of the values among them
    keys: BTreeSet<String>,
    /// What its messages count
    waiting: usize,
}

/// Something that goes in parts. There is one at a time, so the other side needs little room.
#[derive(Debug)]
struct Large {
    script: String,
    data: Rc<[u8]>,
    sent: usize,
    /// What it counts as a waiting message
    counts: usize,
}

/// A packet whose turn it is.
struct Next {
    /// Of its queue
    place: usize,
    packet: Packet,
    /// What follows in parts, if the packet begins that
    large: Option<Rc<[u8]>>,
}

#[derive(Debug)]
pub struct Outbox {
    limit: Limit,
    /// Whose turn is next comes first
    queues: VecDeque<Queue>,
    large: Option<Large>,
    /// The scripts and keys whose values the other side has
    known: BTreeSet<(String, String)>,
    /// When the last packet of what waits went, or since when something waits
    last: Instant,
}

impl Default for Outbox {
    fn default() -> Self {
        Self {
            limit: Limit::sending(),
            queues: VecDeque::new(),
            large: None,
            known: BTreeSet::new(),
            last: Instant::now(),
        }
    }
}

impl Outbox {
    /// Takes a message of a script. `packet` is the size of its packet, if it fits into one.
    pub fn message(
        &mut self,
        now: Instant,
        script: &str,
        name: &str,
        data: &Rc<[u8]>,
        packet: Option<usize>,
    ) -> Sending {
        let waiting = self.queues.iter().find(|queue| queue.script == script);
        if waiting.is_none()
            && let Some(packet) = packet
        {
            let is_turn = !self.queues.is_empty() && self.is_turn(now);
            let reserved = if is_turn { MOST_PACKET + PER_PACKET } else { 0 };
            return if self.limit.has_room(now, packet + reserved) && self.limit.take(now, packet) {
                Sending::Now
            } else {
                Sending::Refused
            };
        }
        let counts = data.len() + PER_MESSAGE;
        if waiting.map_or(0, |queue| queue.waiting) + counts > MOST_WAITING {
            return Sending::Refused;
        }
        let queue = self.queue(now, script);
        queue.waiting += counts;
        queue.items.push_back(Item::Message {
            name: name.into(),
            data: data.clone(),
        });
        Sending::Waits
    }

    /// The value under a key has changed, or is gone.
    pub fn state(&mut self, now: Instant, script: &str, key: &str, is_there: bool) {
        let is_known = self.known.contains(&(script.into(), key.into()));
        if !is_there && !is_known {
            // The other side has never heard of it, and doesn't have to
            let mut queues = self.queues.iter_mut();
            if let Some(queue) = queues.find(|queue| queue.script == script)
                && queue.keys.remove(key)
            {
                let is_this =
                    |item: &Item| matches!(item, Item::State { key: waiting } if waiting == key);
                queue.items.retain(|item| !is_this(item));
            }
            self.drop_empty();
            return;
        }
        let queue = self.queue(now, script);
        if queue.keys.insert(key.into()) {
            queue.items.push_back(Item::State { key: key.into() });
        }
    }

    fn queue(&mut self, now: Instant, script: &str) -> &mut Queue {
        if self.queues.is_empty() {
            self.last = now;
        }
        let place = self.queues.iter().position(|queue| queue.script == script);
        let place = place.unwrap_or_else(|| {
            self.queues.push_back(Queue {
                script: script.into(),
                items: VecDeque::new(),
                keys: BTreeSet::new(),
                waiting: 0,
            });
            self.queues.len() - 1
        });
        &mut self.queues[place]
    }

    fn drop_empty(&mut self) {
        let large = self.large.as_ref().map(|large| &large.script);
        self.queues
            .retain(|queue| !queue.items.is_empty() || large == Some(&queue.script));
    }

    fn is_turn(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last) >= TURN
    }

    /// Sends what waits, as much as may go now. `value` gives a script's value under a key, and
    /// `transmit` tells whether the packet is on its way: if not, the next call tries it again.
    pub fn send(
        &mut self,
        now: Instant,
        value: impl Fn(&str, &str) -> Option<Rc<[u8]>>,
        mut transmit: impl FnMut(&Packet) -> bool,
    ) {
        while let Some(next) = self.next(&value) {
            let free = if self.is_turn(now) { 0 } else { LEFT_FREE };
            let size = next.packet.to_server().map_or(0, |data| data.len());
            if !self.limit.has_room(now, size + free) || !transmit(&next.packet) {
                return;
            }
            self.limit.take(now, size);
            self.last = now;
            self.note_sent(next);
        }
    }

    fn next(&self, value: impl Fn(&str, &str) -> Option<Rc<[u8]>>) -> Option<Next> {
        let mut queues = self.queues.iter().enumerate();
        queues.find_map(|(place, queue)| {
            let alone = |packet| Next {
                place,
                packet,
                large: None,
            };
            let script = queue.script.clone();
            if let Some(large) = &self.large
                && large.script == script
            {
                let rest = &large.data[large.sent..];
                let data = rest[..rest.len().min(PART)].to_vec();
                return Some(alone(Packet::Part { data }));
            }
            let (kind, name, data) = match queue.items.front()? {
                Item::Message { name, data } => (Kind::Message, name.clone(), data.clone()),
                Item::State { key } => {
                    let key = key.clone();
                    match value(&script, &key) {
                        Some(value) => (Kind::State, key, value),
                        None => return Some(alone(Packet::Cleared { script, key })),
                    }
                }
            };
            if data.len() <= MOST_DATA {
                let packet = Packet::small(kind, script, name, data.to_vec());
                return Some(alone(packet));
            }
            // Waits until the large thing of another script is through
            self.large.is_none().then(|| Next {
                place,
                packet: Packet::Start {
                    kind,
                    script,
                    name,
                    size: data.len(),
                },
                large: Some(data),
            })
        })
    }

    fn note_sent(&mut self, sent: Next) {
        let Some(mut queue) = self.queues.remove(sent.place) else {
            return;
        };
        if let Packet::Part { data } = &sent.packet {
            self.large.take_if(|large| {
                large.sent += data.len();
                let is_done = large.sent == large.data.len();
                if is_done {
                    queue.waiting -= large.counts;
                }
                is_done
            });
        } else {
            let counts = match queue.items.pop_front() {
                Some(Item::Message { data, .. }) => data.len() + PER_MESSAGE,
                Some(Item::State { key }) => {
                    queue.keys.remove(&key);
                    let known = (queue.script.clone(), key);
                    if matches!(sent.packet, Packet::Cleared { .. }) {
                        self.known.remove(&known);
                    } else {
                        self.known.insert(known);
                    }
                    0
                }
                None => 0,
            };
            if let Some(data) = sent.large {
                self.large = Some(Large {
                    script: queue.script.clone(),
                    data,
                    sent: 0,
                    counts,
                });
            } else {
                queue.waiting -= counts;
            }
        }
        // The others come first now
        self.queues.push_back(queue);
        self.drop_empty();
    }

    /// The script has stopped on one of the two sides, so nothing of it goes any more.
    pub fn forget(&mut self, script: &str) {
        self.queues.retain(|queue| queue.script != script);
        self.large.take_if(|large| large.script == script);
        self.known.retain(|(of, _)| of != script);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use super::*;
    use crate::inbox::Inbox;

    /// Both sides of a connection: an outbox, and what came out on the other side.
    struct Line {
        outbox: Outbox,
        inbox: Inbox,
        now: Instant,
        values: BTreeMap<String, Rc<[u8]>>,
        packets: usize,
        /// `script name size` of what has arrived
        arrived: Vec<String>,
    }

    impl Line {
        fn new() -> Self {
            Self {
                outbox: Outbox::default(),
                inbox: Inbox::default(),
                now: Instant::now(),
                values: BTreeMap::new(),
                packets: 0,
                arrived: vec![],
            }
        }

        fn message(&mut self, script: &str, name: &str, size: usize) -> Sending {
            let data: Rc<[u8]> = (0..size).map(|place| (place * 7 / 3) as u8).collect();
            let packet = (size <= 800).then_some(8 + script.len() + name.len() + size);
            let sending = self.outbox.message(self.now, script, name, &data, packet);
            if sending == Sending::Now {
                self.arrived.push(format!("{script} {name} {size}"));
            }
            sending
        }

        fn set(&mut self, key: &str, size: usize) {
            self.values.insert(key.into(), vec![1; size].into());
            self.outbox.state(self.now, "radio", key, true);
        }

        fn clear(&mut self, key: &str) {
            self.values.remove(key);
            self.outbox.state(self.now, "radio", key, false);
        }

        /// Goes on for some time, with a frame every 10 ms.
        fn wait(&mut self, milliseconds: u64) {
            for _ in 0..milliseconds / 10 {
                self.now += Duration::from_millis(10);
                self.frame();
            }
        }

        fn frame(&mut self) {
            let sent = RefCell::new(vec![]);
            let value = |_: &str, key: &str| self.values.get(key).cloned();
            self.outbox.send(self.now, value, |packet| {
                sent.borrow_mut().push(packet.to_server().unwrap());
                true
            });
            for data in sent.into_inner() {
                self.packets += 1;
                let packet = match Packet::from_player(&data).unwrap() {
                    Packet::Start {
                        kind,
                        script,
                        name,
                        size,
                    } => {
                        self.inbox.start(self.now, kind, script, name, size);
                        continue;
                    }
                    Packet::Part { data } => match self.inbox.part(self.now, &data) {
                        Some(whole) => whole,
                        None => continue,
                    },
                    packet => packet,
                };
                self.arrived.push(match packet {
                    Packet::Message { script, name, data } => {
                        let is_right = data
                            .iter()
                            .enumerate()
                            .all(|(place, byte)| *byte == (place * 7 / 3) as u8);
                        assert!(is_right, "{name}");
                        format!("{script} {name} {}", data.len())
                    }
                    Packet::State { key, value, .. } => format!("{key}={}", value.len()),
                    Packet::Cleared { key, .. } => format!("{key} cleared"),
                    packet => panic!("{packet:?}"),
                });
            }
        }
    }

    #[test]
    fn the_messages_of_a_script_keep_their_order() {
        let mut line = Line::new();
        assert_eq!(line.message("radio", "before", 10), Sending::Now);
        assert_eq!(line.message("radio", "large", 262_144), Sending::Waits);
        assert_eq!(line.message("radio", "between", 10), Sending::Waits);
        assert_eq!(line.message("radio", "edge", 801), Sending::Waits);
        assert_eq!(line.message("radio", "after", 800), Sending::Waits);
        line.wait(18_000);
        assert_eq!(
            line.arrived,
            [
                "radio before 10",
                "radio large 262144",
                "radio between 10",
                "radio edge 801",
                "radio after 800"
            ]
        );
        // From here on small ones go at once again
        assert_eq!(line.message("radio", "last", 10), Sending::Now);
    }

    #[test]
    fn a_large_message_keeps_to_the_limit() {
        let mut line = Line::new();
        line.message("radio", "large", 262_144);
        line.wait(15_500);
        assert!(line.arrived.is_empty());
        // 274 parts at 16 to 17 per second
        assert!((240..274).contains(&line.packets), "{}", line.packets);
    }

    #[test]
    fn small_messages_of_other_scripts_go_past_a_large_one() {
        let mut line = Line::new();
        line.message("radio", "large", 262_144);
        for _ in 0..10 {
            line.wait(1000);
            // 7 KiB at once
            for _ in 0..8 {
                assert_eq!(line.message("horn", "small", 800), Sending::Now);
            }
        }
        assert_eq!(line.arrived.len(), 80);
    }

    #[test]
    fn small_messages_can_not_hold_up_a_large_one_for_good() {
        let mut line = Line::new();
        line.message("radio", "large", 10_000);
        let mut small = 0;
        for _ in 0..1500 {
            line.wait(10);
            while line.message("horn", "small", 0) == Sending::Now {
                small += 1;
            }
        }
        assert!(small > 1000, "{small}");
        assert!(line.arrived.contains(&"radio large 10000".to_owned()));
    }

    #[test]
    fn large_messages_of_two_scripts_come_one_after_the_other() {
        let mut line = Line::new();
        line.message("radio", "large", 9000);
        line.frame();
        line.message("horn", "large", 5000);
        line.message("horn", "after", 1);
        line.wait(2000);
        let expected = ["radio large 9000", "horn large 5000", "horn after 1"];
        assert_eq!(line.arrived, expected);
    }

    #[test]
    fn too_much_that_waits_is_refused() {
        let mut line = Line::new();
        for _ in 0..2 {
            assert_eq!(line.message("radio", "large", 262_144), Sending::Waits);
        }
        assert_eq!(line.message("radio", "large", 262_144), Sending::Refused);
        // Each script for itself
        assert_eq!(line.message("horn", "large", 262_144), Sending::Waits);
        // Many empty ones aren't free either
        let more = (0..9999).take_while(|_| line.message("radio", "", 0) == Sending::Waits);
        assert!(more.count() < 100);
    }

    #[test]
    fn only_the_newest_value_goes() {
        let mut line = Line::new();
        for size in 1..100 {
            line.set("score", size);
        }
        line.frame();
        assert_eq!(line.arrived, ["score=99"]);
        // Also while an older large one is on its way
        line.set("map", 5000);
        line.frame();
        line.set("map", 5001);
        line.set("map", 5002);
        line.wait(2000);
        assert_eq!(line.arrived[1..], ["map=5000", "map=5002"]);
    }

    #[test]
    fn a_message_comes_after_the_state_that_was_set_before_it() {
        let mut line = Line::new();
        line.set("map", 20_000);
        line.set("score", 1);
        assert_eq!(line.message("radio", "look", 1), Sending::Waits);
        line.wait(3000);
        assert_eq!(line.arrived, ["map=20000", "score=1", "radio look 1"]);
    }

    #[test]
    fn a_value_that_nobody_has_seen_goes_without_a_word() {
        let mut line = Line::new();
        for index in 0..1000 {
            line.set(&index.to_string(), 1);
            line.clear(&index.to_string());
        }
        assert!(line.outbox.queues.is_empty());
        line.set("score", 1);
        line.frame();
        line.clear("score");
        line.clear("score");
        line.frame();
        line.frame();
        assert_eq!(line.arrived, ["score=1", "score cleared"]);
    }

    #[test]
    fn what_the_game_refuses_is_tried_again() {
        let mut line = Line::new();
        line.set("score", 1);
        let mut tries = 0;
        for _ in 0..2 {
            let value = |_: &str, _: &str| Some(Rc::from([1]));
            line.outbox.send(line.now, value, |_| {
                tries += 1;
                false
            });
        }
        assert_eq!(tries, 2);
        line.frame();
        assert_eq!(line.arrived, ["score=1"]);
    }

    #[test]
    fn nothing_goes_of_a_script_that_has_stopped() {
        let mut line = Line::new();
        line.message("radio", "large", 20_000);
        line.message("horn", "large", 5000);
        line.frame();
        line.outbox.forget("radio");
        line.inbox.forget("radio");
        line.wait(2000);
        assert_eq!(line.arrived, ["horn large 5000"]);
        assert!(line.outbox.queues.is_empty());
    }
}
