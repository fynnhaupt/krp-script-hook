//! Polls of scripts, in which players vote with a command in the chat. The game's own polls can only
//! ask what the players' games have a text for; those are in `game_polls.rs`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use krp_script_hook_host::log;
use krp_script_hook_host::scripts::{self, Refusal};
use krp_script_hook_sdk::abi::{Call, ScriptId, Str};
use krp_script_hook_sdk::server::{self, Event, PlayerId, PollState, abi};

use crate::{chat, players};

/// The server hook's own command, with which players vote
pub const VOTE: &str = "vote";
/// In seconds
const LENGTHS: std::ops::RangeInclusive<u32> = 5..=3600;
/// More than a server has places
const MOST_VOTES: u32 = 1000;
/// What comes before the result
const OVER: &str = "Poll over.";

struct Poll {
    owner: ScriptId,
    question: String,
    answers: Vec<String>,
    end: Instant,
    /// The place of the answer that each player has voted for
    votes: BTreeMap<PlayerId, usize>,
}

/// How an answer is offered, with its votes if they are to be read.
fn choice(number: usize, answer: &str, votes: Option<u32>) -> String {
    let votes = votes.map_or_else(String::new, |votes| format!(" ({votes})"));
    format!("/{VOTE} {number}: {answer}{votes}")
}

/// An answer in the result.
fn total(answer: &str, votes: u32, end: &str) -> String {
    format!("{answer}: {votes}{end}")
}

/// Joins texts to lines that the chat takes. Each text must fit into a line behind the start.
fn lines(start: &str, texts: impl Iterator<Item = String>) -> Vec<String> {
    let mut lines = vec![start.to_owned()];
    for text in texts {
        if let Some(line) = lines.last_mut() {
            let longer = if line.is_empty() {
                text.clone()
            } else {
                format!("{line} {text}")
            };
            if chat::line(&longer).is_ok() {
                *line = longer;
            } else {
                lines.push(text);
            }
        }
    }
    lines
}

impl Poll {
    /// Fails for what players couldn't read or answer.
    fn check(&self, seconds: u32) -> Result<(), String> {
        const MOST: usize = server::Poll::MOST_ANSWERS;
        if !LENGTHS.contains(&seconds) {
            return Err(format!(
                "{seconds} seconds is not from {} to {}",
                LENGTHS.start(),
                LENGTHS.end()
            ));
        }
        if !(2..=MOST).contains(&self.answers.len()) {
            return Err(format!("a poll has 2 to {MOST} answers"));
        }
        for (index, answer) in self.answers.iter().enumerate() {
            if answer.trim().is_empty() {
                return Err("an answer is empty".into());
            }
            if self.answers[..index].contains(answer) {
                return Err(format!("there are two answers {answer:?}"));
            }
            // The longest that is written with it
            chat::line(&format!("{OVER} {}", total(answer, MOST_VOTES, ",")))?;
            chat::line(&choice(MOST, answer, Some(MOST_VOTES)))?;
        }
        if self.question.trim().is_empty() {
            return Err("a poll has a question".into());
        }
        chat::line(&self.headline(*LENGTHS.end()))?;
        Ok(())
    }

    fn headline(&self, seconds: u32) -> String {
        format!("Poll: {} ({seconds} s left)", self.question)
    }

    fn seconds_left(&self, now: Instant) -> f32 {
        self.end.saturating_duration_since(now).as_secs_f32()
    }

    /// The votes for each answer.
    fn count(&self) -> Vec<u32> {
        let mut count = vec![0; self.answers.len()];
        for answer in self.votes.values() {
            count[*answer] += 1;
        }
        count
    }

    fn state(&self, players: usize, now: Instant) -> PollState {
        PollState::new(&self.count(), players as u32, self.seconds_left(now))
    }

    /// The question and how to answer it.
    fn ask(&self, now: Instant) -> Vec<String> {
        let answers = (1..).zip(&self.answers);
        self.with_headline(
            now,
            answers.map(|(number, answer)| choice(number, answer, None)),
        )
    }

    /// How it stands.
    fn stand(&self, now: Instant) -> Vec<String> {
        let answers = (1..).zip(self.answers.iter().zip(self.count()));
        self.with_headline(
            now,
            answers.map(|(number, (answer, votes))| choice(number, answer, Some(votes))),
        )
    }

    fn with_headline(&self, now: Instant, answers: impl Iterator<Item = String>) -> Vec<String> {
        let mut all = vec![self.headline(self.seconds_left(now).ceil() as u32)];
        all.extend(lines("", answers));
        all
    }

    fn result(&self) -> Vec<String> {
        let last = self.answers.len() - 1;
        let answers = self.answers.iter().zip(self.count()).enumerate();
        lines(
            OVER,
            answers.map(|(index, (answer, votes))| {
                total(answer, votes, if index < last { "," } else { "" })
            }),
        )
    }

    /// Takes what a player has written behind `/vote`. Returns what to answer.
    fn vote(&mut self, player: PlayerId, written: &str, now: Instant) -> Vec<String> {
        let written = written.trim();
        if written.is_empty() {
            return self.stand(now);
        }
        let place = written.parse::<usize>().ok();
        let place = place.and_then(|number| number.checked_sub(1));
        match place.and_then(|place| Some((place, self.answers.get(place)?))) {
            Some((place, answer)) => {
                self.votes.insert(player, place);
                vec![format!("Your vote: {answer}")]
            }
            None => vec![format!(
                "Write /{VOTE} and a number from 1 to {}",
                self.answers.len()
            )],
        }
    }
}

thread_local! {
    static RUNNING: RefCell<Option<Poll>> = const { RefCell::new(None) };
    /// Players may write votes, also late ones
    static WAS_HELD: Cell<bool> = const { Cell::new(false) };
}

/// Whether what players write can be a vote.
pub fn takes_votes() -> bool {
    WAS_HELD.get()
}

/// What `/help vote` says.
pub fn help() -> Vec<String> {
    vec![
        format!("Write /{VOTE} <number>"),
        format!("Votes in a poll. /{VOTE} alone tells how it stands"),
    ]
}

fn tell_all(lines: &[String]) {
    for line in lines {
        // Outside a server there is nobody to tell
        if let Err(error) = chat::send(None, line) {
            log::warning(format!("the players can't be told of a poll: {error}"));
            return;
        }
    }
}

/// Starts a poll of a script and asks the players.
///
/// # Safety
/// The parts of the poll must be valid.
pub unsafe fn start(owner: ScriptId, poll: &abi::Poll) -> Result<(), Refusal> {
    // SAFETY: guaranteed by the caller.
    let (question, answers) = unsafe {
        // Without answers, a script may pass no list
        let answers = if poll.answer_count == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(poll.answers, poll.answer_count)
        };
        let answers: Vec<_> = answers.iter().map(|answer: &Str| answer.read()).collect();
        (poll.question.read(), answers)
    };
    let now = Instant::now();
    let new = Poll {
        owner,
        question,
        answers,
        end: now + Duration::from_secs(poll.seconds.into()),
        votes: BTreeMap::new(),
    };
    new.check(poll.seconds)?;
    match RUNNING.with_borrow(|running| running.as_ref().map(|poll| poll.owner)) {
        Some(other) if other == owner => {
            return Err("this script has a poll already".to_owned().into());
        }
        Some(other) => return Err(Refusal::Taken(other)),
        None => {}
    }
    tell_all(&new.ask(now));
    RUNNING.set(Some(new));
    WAS_HELD.set(true);
    Ok(())
}

pub fn state(owner: ScriptId) -> Option<PollState> {
    let players = players::all().len();
    RUNNING.with_borrow(|running| {
        let poll = running.as_ref().filter(|poll| poll.owner == owner)?;
        Some(poll.state(players, Instant::now()))
    })
}

/// Ends the poll of a script with the votes so far.
pub fn end(owner: ScriptId) {
    let ended = RUNNING.with_borrow_mut(|running| running.take_if(|poll| poll.owner == owner));
    if let Some(poll) = ended {
        tell_result(poll);
    }
}

/// Ends the poll of a script without a result.
pub fn cancel(owner: ScriptId) {
    let cancelled = RUNNING.with_borrow_mut(|running| running.take_if(|poll| poll.owner == owner));
    if cancelled.is_some() {
        tell_all(&["The poll was cancelled.".to_owned()]);
    }
}

/// Counts the votes if the time is up.
pub fn frame() {
    let now = Instant::now();
    let ended = RUNNING.with_borrow_mut(|running| running.take_if(|poll| poll.end <= now));
    if let Some(poll) = ended {
        tell_result(poll);
    }
}

/// Tells the players at once, and the script with the next events: its own call may be running.
fn tell_result(poll: Poll) {
    tell_all(&poll.result());
    let state = PollState::new(&poll.count(), players::all().len() as u32, 0.0);
    scripts::later(move || {
        scripts::call(poll.owner, Call::Event, &Event::PollEnded(state));
    });
}

/// Asks somebody who has just joined.
pub fn join(player: PlayerId) {
    // One that starts before the next frame asks him with all others
    if RUNNING.with_borrow(Option::is_none) {
        return;
    }
    scripts::later(move || {
        let lines = RUNNING.with_borrow(|running| {
            let poll = running.as_ref();
            poll.map(|poll| poll.ask(Instant::now()))
        });
        for line in lines.unwrap_or_default() {
            chat::answer(player, &line);
        }
    });
}

/// A player isn't there any more, and neither is the vote.
pub fn leave(player: PlayerId) {
    RUNNING.with_borrow_mut(|running| {
        if let Some(poll) = running {
            poll.votes.remove(&player);
        }
    });
}

/// Takes what a player has written behind `/vote`. Returns what to answer.
pub fn vote(player: PlayerId, written: &str) -> Vec<String> {
    RUNNING.with_borrow_mut(|running| match running {
        Some(poll) => poll.vote(player, written, Instant::now()),
        None => vec!["There is no poll now".to_owned()],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX: PlayerId = PlayerId(11);
    const ZOE: PlayerId = PlayerId(12);

    fn poll(answers: &[&str]) -> Poll {
        Poll {
            owner: 1,
            question: "Rain in the final?".into(),
            answers: answers.iter().map(ToString::to_string).collect(),
            end: Instant::now() + Duration::from_secs(30),
            votes: BTreeMap::new(),
        }
    }

    fn vote(poll: &mut Poll, player: PlayerId, written: &str) -> String {
        poll.vote(player, written, Instant::now()).join("|")
    }

    #[test]
    fn a_player_has_one_vote_and_can_change_it() {
        let mut poll = poll(&["Yes", "No"]);
        assert_eq!(vote(&mut poll, MAX, "1"), "Your vote: Yes");
        assert_eq!(vote(&mut poll, ZOE, " 1 "), "Your vote: Yes");
        assert_eq!(vote(&mut poll, MAX, "2"), "Your vote: No");
        assert_eq!(poll.count(), [1, 1]);
        for wrong in ["0", "3", "-1", "yes", "1 2", "99999999999999999999"] {
            assert_eq!(
                vote(&mut poll, MAX, wrong),
                "Write /vote and a number from 1 to 2"
            );
        }
        assert_eq!(poll.count(), [1, 1]);
    }

    #[test]
    fn players_read_the_question_the_state_and_the_result() {
        let mut poll = poll(&["Yes", "No"]);
        let start = poll.end - Duration::from_secs(30);
        assert_eq!(
            poll.ask(start),
            [
                "Poll: Rain in the final? (30 s left)",
                "/vote 1: Yes /vote 2: No"
            ]
        );
        vote(&mut poll, MAX, "2");
        assert_eq!(
            poll.vote(ZOE, "", start + Duration::from_millis(20_100)),
            [
                "Poll: Rain in the final? (10 s left)",
                "/vote 1: Yes (0) /vote 2: No (1)"
            ]
        );
        assert_eq!(poll.result(), ["Poll over. Yes: 0, No: 1"]);
    }

    #[test]
    fn who_leaves_takes_the_vote_along_and_can_vote_again() {
        RUNNING.set(Some(poll(&["Yes", "No"])));
        super::vote(MAX, "1");
        super::vote(ZOE, "2");
        leave(MAX);
        let count = || RUNNING.with_borrow(|running| running.as_ref().unwrap().count());
        assert_eq!(count(), [0, 1]);
        super::vote(MAX, "2");
        assert_eq!(count(), [0, 2]);
        RUNNING.set(None);
        assert_eq!(super::vote(MAX, "1"), ["There is no poll now"]);
    }

    #[test]
    fn long_answers_go_into_several_lines() {
        let answers: Vec<_> = (0..8)
            .map(|index| format!("{index}{}", "ö".repeat(79)))
            .collect();
        let answers: Vec<_> = answers.iter().map(String::as_str).collect();
        let poll = poll(&answers);
        assert_eq!(poll.check(30), Ok(()));
        let now = Instant::now();
        for lines in [poll.ask(now), poll.stand(now), poll.result()] {
            assert!(lines.len() >= 8);
            assert!(lines.iter().all(|line| chat::line(line).is_ok()));
            assert!(lines.iter().all(|line| !line.is_empty()), "{lines:?}");
        }
    }

    #[test]
    fn refuses_what_players_cannot_read_or_answer() {
        let fails = |answers: &[&str], seconds| poll(answers).check(seconds).unwrap_err();
        assert!(fails(&["Yes", "No"], 4).contains("not from 5 to 3600"));
        assert!(fails(&["Yes", "No"], 3601).contains("not from 5 to 3600"));
        assert!(fails(&["Yes"], 30).contains("2 to 8 answers"));
        assert!(fails(&["x"; 9], 30).contains("2 to 8 answers"));
        assert!(fails(&["Yes", "Yes"], 30).contains("two answers"));
        assert!(fails(&["Yes", " "], 30).contains("empty"));
        assert!(fails(&["Yes", "two\nlines"], 30).contains("line breaks"));
        assert!(fails(&["Yes", &"x".repeat(90)], 30).contains("more than 99 bytes"));
        let asks = |question: &str| {
            let poll = Poll {
                question: question.into(),
                ..poll(&["Yes", "No"])
            };
            poll.check(30)
        };
        assert!(asks("").is_err() && asks(&"x".repeat(90)).is_err());
        assert!(asks(&"x".repeat(75)).is_ok());
    }
}
