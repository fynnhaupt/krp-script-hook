use super::Player;
use crate::SessionKind;

/// A question to all players, for [`Context::start_poll`](super::Context::start_poll).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Poll {
    pub(super) question: String,
    pub(super) seconds: u32,
    pub(super) answers: Vec<String>,
}

impl Poll {
    /// The most answers that a poll can have.
    pub const MOST_ANSWERS: usize = 8;

    /// A question that players can answer for this many seconds. It has no answers yet: add them
    /// with [`with`](Self::with).
    pub fn new(question: &str, seconds: u32) -> Self {
        Self {
            question: question.to_owned(),
            seconds,
            answers: vec![],
        }
    }

    /// The same with one more answer.
    pub fn with(mut self, answer: &str) -> Self {
        self.answers.push(answer.to_owned());
        self
    }
}

/// How a [poll](super#polls) stands, or how it ended.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PollState {
    votes: [u32; Poll::MOST_ANSWERS],
    answers: u32,
    /// How many players are there and could vote.
    pub players: u32,
    /// How long it still runs; `0` once it has ended.
    pub seconds_left: f32,
}

impl PollState {
    /// For the server hook: the votes for each answer, of which there are at most
    /// [`Poll::MOST_ANSWERS`].
    #[doc(hidden)]
    pub fn new(votes: &[u32], players: u32, seconds_left: f32) -> Self {
        let mut state = Self {
            answers: votes.len().min(Poll::MOST_ANSWERS) as u32,
            players,
            seconds_left,
            ..Self::default()
        };
        for (place, count) in state.votes.iter_mut().zip(votes) {
            *place = *count;
        }
        state
    }

    /// The votes for each answer, in the order of the poll's answers.
    pub fn votes(&self) -> &[u32] {
        let answers = self.answers as usize;
        &self.votes[..answers.min(self.votes.len())]
    }

    /// The answer with the most votes, as its place in the poll from `0`. None if nobody has voted, or
    /// if two answers share the most votes.
    pub fn winner(&self) -> Option<usize> {
        let most = *self.votes().iter().max()?;
        let mut best = (0..).zip(self.votes()).filter(|(_, votes)| **votes == most);
        let (winner, _) = best.next()?;
        (most > 0 && best.next().is_none()).then_some(winner)
    }
}

/// What an admin orders, or what one of the game's own polls is about.
//
// The C interface passes it as this tagged union. New ones go to the end.
#[repr(C, u32)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Order {
    /// Removes this player, who may come back.
    Kick(Player),
    /// Removes and bans this player.
    Ban(Player),
    /// Starts a session.
    StartSession(SessionKind),
    /// Changes the starting grid of a race.
    ChangeGrid,
    /// Disqualifies a driver.
    Disqualify {
        #[allow(missing_docs)]
        number: i32,
    },
    /// Puts the ground back to what the track came with, as
    /// [`Context::reset_track_surface`](super::Context::reset_track_surface) does. Unlike that, it
    /// also puts soft ground back.
    ResetTrackSurface,
    /// Starts the event again, with the settings that the admin has chosen. The game does that at
    /// once: [`Event::EventStarted`](super::Event::EventStarted) follows, and whoever was on the track
    /// or watching has lost his game.
    RestartEvent,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_winner_has_more_votes_than_any_other() {
        let winner = |votes: &[u32]| PollState::new(votes, 9, 0.0).winner();
        assert_eq!(winner(&[2, 3]), Some(1));
        assert_eq!(winner(&[4, 1, 3]), Some(0));
        assert_eq!(winner(&[3, 1, 3]), None);
        assert_eq!(winner(&[0, 0]), None);
        assert_eq!(winner(&[]), None);
    }

    #[test]
    fn a_state_has_a_count_for_each_answer() {
        let state = PollState::new(&[1, 0, 2], 5, 3.5);
        assert_eq!(state.votes(), [1, 0, 2]);
        assert_eq!((state.players, state.seconds_left), (5, 3.5));
    }
}
