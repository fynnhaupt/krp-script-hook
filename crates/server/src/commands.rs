//! Commands of scripts, which players write into the chat. A line of a player comes here before the
//! game sees it, and the script hears of it in the next frame.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Instant;

use krp_script_hook_host::scripts::{self, Refusal};
use krp_script_hook_sdk::abi::ScriptId;
use krp_script_hook_sdk::server::abi::{self, ArgumentKind, Call, Str};
use krp_script_hook_sdk::server::{Player, PlayerId};

use crate::{chat, players, polls};

/// The server hook's own command
const HELP: &str = "help";
const MOST_NAME: usize = 20;
const MOST_ARGUMENTS: usize = 8;

/// How many commands a player can write at once
const BURST: f64 = 5.0;
/// How many more each second
const PER_SECOND: f64 = 1.0;

struct Argument {
    name: String,
    kind: ArgumentKind,
    is_optional: bool,
}

struct Command {
    owner: ScriptId,
    help: String,
    arguments: Vec<Argument>,
}

impl Command {
    /// Fails for what players couldn't write or read.
    fn check(&self, name: &str) -> Result<(), String> {
        check_name(name)?;
        if self.arguments.len() > MOST_ARGUMENTS {
            return Err(format!("a command has at most {MOST_ARGUMENTS} arguments"));
        }
        for (index, argument) in self.arguments.iter().enumerate() {
            check_name(&argument.name)?;
            if ![ArgumentKind::WORD, ArgumentKind::NUMBER, ArgumentKind::TEXT]
                .contains(&argument.kind)
            {
                return Err(format!("there is no {:?}", argument.kind));
            }
            let (before, behind) = (&self.arguments[..index], &self.arguments[index + 1..]);
            if before.iter().any(|other| other.name == argument.name) {
                return Err(format!("there are two arguments {:?}", argument.name));
            }
            if argument.kind == ArgumentKind::TEXT && !behind.is_empty() {
                return Err(format!("nothing can follow the text {:?}", argument.name));
            }
            if argument.is_optional && behind.iter().any(|other| !other.is_optional) {
                return Err(format!(
                    "only optional arguments can follow {:?}",
                    argument.name
                ));
            }
        }
        chat::line(&self.usage(name))?;
        chat::line(&self.help)?;
        Ok(())
    }

    /// How a player writes it.
    fn usage(&self, name: &str) -> String {
        let mut usage = format!("Write /{name}");
        for Argument {
            name, is_optional, ..
        } in &self.arguments
        {
            usage += &if *is_optional {
                format!(" [{name}]")
            } else {
                format!(" <{name}>")
            };
        }
        usage
    }

    /// What was written for each argument, or nothing if it doesn't fit.
    fn values(&self, written: &str) -> Option<Vec<(String, String)>> {
        let mut rest = written.trim();
        let mut values = vec![];
        for argument in &self.arguments {
            if rest.is_empty() {
                if argument.is_optional {
                    break;
                }
                return None;
            }
            let value = if argument.kind == ArgumentKind::TEXT {
                std::mem::take(&mut rest)
            } else {
                let (word, behind) = split_word(rest);
                rest = behind;
                word
            };
            if argument.kind == ArgumentKind::NUMBER && value.parse::<i32>().is_err() {
                return None;
            }
            values.push((argument.name.clone(), value.to_owned()));
        }
        rest.is_empty().then_some(values)
    }
}

fn check_name(name: &str) -> Result<(), String> {
    let is_known = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    if (1..=MOST_NAME).contains(&name.len()) && name.bytes().all(is_known) {
        return Ok(());
    }
    Err(format!(
        "the name {name:?} is not 1 to {MOST_NAME} letters from a to z, digits, - and _"
    ))
}

/// The first word, and the rest without the space between.
fn split_word(text: &str) -> (&str, &str) {
    let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    (word, rest.trim_start())
}

/// The part of a line behind its `/`, if it starts with one. Control characters become spaces.
fn behind_slash(line: &str) -> Option<String> {
    let line = line.replace(char::is_control, " ");
    let command = line.trim().strip_prefix('/')?;
    Some(command.trim_start().to_owned())
}

/// A command of a script, as a player has written it.
#[derive(Debug, PartialEq)]
struct Written {
    owner: ScriptId,
    name: String,
    values: Vec<(String, String)>,
}

/// The commands by their names in lower case.
#[derive(Default)]
struct Commands(BTreeMap<String, Command>);

impl Commands {
    fn register(&mut self, name: &str, command: Command) -> Result<(), Refusal> {
        command.check(name)?;
        let name = name.to_ascii_lowercase();
        if [HELP, polls::VOTE].contains(&name.as_str()) {
            return Err(format!("/{name} is krp-server's own command").into());
        }
        if let Some(known) = self.0.get(&name)
            && known.owner != command.owner
        {
            return Err(Refusal::Taken(known.owner));
        }
        self.0.insert(name, command);
        Ok(())
    }

    fn forget(&mut self, owner: ScriptId) {
        self.0.retain(|_, command| command.owner != owner);
    }

    /// What a player has written, or what to answer him if no script gets it.
    fn read(&self, line: &str) -> Result<Written, Vec<String>> {
        let (name, rest) = split_word(line);
        let name = name.to_ascii_lowercase();
        // Somebody who writes only `/` wants to know what there is
        if name == HELP || name.is_empty() {
            return Err(self.help(rest));
        }
        let command = self.0.get(&name).ok_or_else(|| vec![unknown(&name)])?;
        let values = command
            .values(rest)
            .ok_or_else(|| vec![command.usage(&name)])?;
        Ok(Written {
            owner: command.owner,
            name,
            values,
        })
    }

    /// The answer to `/help`: about one command if there is a word behind it.
    fn help(&self, about: &str) -> Vec<String> {
        let (name, _) = split_word(about);
        let name = name.strip_prefix('/').unwrap_or(name).to_ascii_lowercase();
        if let Some(command) = self.0.get(&name) {
            let mut answer = vec![command.usage(&name)];
            answer.extend(Some(command.help.clone()).filter(|help| !help.is_empty()));
            return answer;
        }
        if name == polls::VOTE {
            return polls::help();
        }
        if !name.is_empty() && name != HELP {
            return vec![unknown(&name)];
        }
        let mut lines = vec!["Commands:".to_owned()];
        let vote = polls::takes_votes().then_some(polls::VOTE);
        for name in self.0.keys().map(String::as_str).chain(vote) {
            if let Some(line) = lines.last_mut() {
                // Names are ASCII, so this is their size in every code page
                if line.len() + " /".len() + name.len() > chat::MOST_BYTES {
                    lines.push(format!("/{name}"));
                } else {
                    *line += &format!(" /{name}");
                }
            }
        }
        lines.push(format!("Write /{HELP} <command> to read more about one"));
        lines
    }
}

fn unknown(name: &str) -> String {
    format!("There is no command /{name}. Write /{HELP}")
}

/// How many commands a player may still write.
struct Allowance {
    left: f64,
    at: Instant,
    /// Has been told that it was too much
    is_told: bool,
}

impl Allowance {
    fn new(now: Instant) -> Self {
        Self {
            left: BURST,
            at: now,
            is_told: false,
        }
    }

    /// Counts a command, if there is still one left.
    fn take(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f64();
        self.at = now;
        self.left = (self.left + elapsed * PER_SECOND).min(BURST);
        let may = self.left >= 1.0;
        if may {
            self.left -= 1.0;
            self.is_told = false;
        }
        may
    }
}

thread_local! {
    static COMMANDS: RefCell<Commands> = RefCell::default();
    static ALLOWANCES: RefCell<BTreeMap<PlayerId, Allowance>> = RefCell::default();
}

/// Registers a command for a script.
///
/// # Safety
/// The parts of the command must be valid.
pub unsafe fn register(owner: ScriptId, command: &abi::Command) -> Result<(), Refusal> {
    // SAFETY: guaranteed by the caller.
    let (name, help, arguments) = unsafe {
        // Without arguments, a script may pass no list
        let arguments = if command.argument_count == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(command.arguments, command.argument_count)
        };
        let arguments = arguments.iter().map(|argument| Argument {
            name: argument.name.read(),
            kind: argument.kind,
            is_optional: argument.is_optional,
        });
        (
            command.name.read(),
            command.help.read(),
            arguments.collect(),
        )
    };
    let command = Command {
        owner,
        help,
        arguments,
    };
    COMMANDS.with_borrow_mut(|commands| commands.register(&name, command))
}

/// Takes away all commands of a script.
pub fn forget(owner: ScriptId) {
    COMMANDS.with_borrow_mut(|commands| commands.forget(owner));
}

/// A player isn't there any more.
pub fn leave(player: PlayerId) {
    ALLOWANCES.with_borrow_mut(|allowances| allowances.remove(&player));
}

/// Takes a line that a player has written to everybody, if it is a command. Returns whether it is:
/// nobody else must see it then.
pub fn take(player: PlayerId, line: &str) -> bool {
    if COMMANDS.with_borrow(|commands| commands.0.is_empty()) && !polls::takes_votes() {
        return false;
    }
    let Some(line) = behind_slash(line) else {
        return false;
    };
    // A game that hasn't loaded yet doesn't write, but a changed one may
    if let Some(player) = players::joined(player) {
        take_from(player, line, Instant::now());
    }
    true
}

/// Lets a player's command run in the next frame, unless he writes too many.
fn take_from(player: Player, line: String, now: Instant) {
    let id = player.id;
    let (may, tells) = ALLOWANCES.with_borrow_mut(|allowances| {
        let allowance = allowances.entry(id).or_insert_with(|| Allowance::new(now));
        let may = allowance.take(now);
        (
            may,
            !may && !std::mem::replace(&mut allowance.is_told, true),
        )
    });
    if may {
        run_later(player, line);
    } else if tells {
        scripts::later(move || chat::answer(id, "Too many commands at once, wait a moment"));
    }
}

/// Runs what a player has written behind the `/` in the next frame, in order with the events.
pub fn run_later(player: Player, line: String) {
    scripts::later(move || run(player, &line));
}

fn run(player: Player, line: &str) {
    let (name, rest) = split_word(line);
    let answers = if name.eq_ignore_ascii_case(polls::VOTE) {
        polls::vote(player.id, rest)
    } else {
        match COMMANDS.with_borrow(|commands| commands.read(line)) {
            Ok(written) => return call(player, &written),
            Err(answers) => answers,
        }
    };
    for answer in answers {
        chat::answer(player.id, &answer);
    }
}

fn call(player: Player, written: &Written) {
    let Written {
        owner,
        name,
        values,
    } = written;
    let values: Vec<_> = values
        .iter()
        .map(|(name, text)| abi::Value {
            name: Str::new(name),
            text: Str::new(text),
        })
        .collect();
    let command = abi::CommandCall {
        player,
        name: Str::new(name),
        values: values.as_ptr(),
        value_count: values.len(),
    };
    if !scripts::call(*owner, Call::Command, &command) {
        chat::answer(player.id, &format!("/{name} failed and is switched off"));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const MARSHAL: ScriptId = 1;
    const GREETER: ScriptId = 2;

    fn argument(name: &str, kind: ArgumentKind) -> Argument {
        Argument {
            name: name.into(),
            kind,
            is_optional: false,
        }
    }

    fn optional(argument: Argument) -> Argument {
        Argument {
            is_optional: true,
            ..argument
        }
    }

    fn command(owner: ScriptId, arguments: Vec<Argument>) -> Command {
        Command {
            owner,
            help: "Does something".into(),
            arguments,
        }
    }

    fn penalty() -> Command {
        command(
            MARSHAL,
            vec![
                argument("driver", ArgumentKind::NUMBER),
                argument("why", ArgumentKind::WORD),
                optional(argument("note", ArgumentKind::TEXT)),
            ],
        )
    }

    fn commands() -> Commands {
        let mut commands = Commands::default();
        commands.register("Penalty", penalty()).unwrap();
        commands.register("best", command(GREETER, vec![])).unwrap();
        commands
    }

    fn values(line: &str) -> Vec<String> {
        let written = commands().read(line).unwrap();
        assert_eq!((written.owner, &*written.name), (MARSHAL, "penalty"));
        let values = written.values.into_iter();
        values
            .map(|(name, value)| format!("{name}={value}"))
            .collect()
    }

    fn answers(line: &str) -> Vec<String> {
        commands().read(line).unwrap_err()
    }

    #[test]
    fn a_command_goes_to_its_script_with_its_arguments() {
        assert_eq!(values("penalty 7 cut"), ["driver=7", "why=cut"]);
        assert_eq!(
            values("PENALTY  -7   cut   the  chicane "),
            ["driver=-7", "why=cut", "note=the  chicane"]
        );
    }

    #[test]
    fn wrong_use_is_answered_with_how_to_write_it() {
        let usage = ["Write /penalty <driver> <why> [note]"];
        for line in [
            "penalty",
            "penalty 7",
            "penalty x cut",
            "penalty 7.5 cut",
            "penalty 99999999999 cut",
        ] {
            assert_eq!(answers(line), usage, "{line}");
        }
        assert_eq!(answers("best 7"), ["Write /best"]);
        assert_eq!(answers("bets"), ["There is no command /bets. Write /help"]);
    }

    #[test]
    fn help_lists_the_commands_of_all_scripts() {
        let list = [
            "Commands: /best /penalty",
            "Write /help <command> to read more about one",
        ];
        assert_eq!(answers("help"), list);
        assert_eq!(answers("Help help"), list);
        assert_eq!(answers(""), list);
        let about = ["Write /penalty <driver> <why> [note]", "Does something"];
        assert_eq!(answers("help penalty"), about);
        assert_eq!(answers("help /Penalty please"), about);
        assert_eq!(answers("help vote")[0], "Write /vote <number>");
        assert_eq!(answers("help x"), ["There is no command /x. Write /help"]);
    }

    #[test]
    fn a_long_list_goes_into_several_lines() {
        let mut commands = Commands::default();
        for index in 10..30 {
            let name = format!("command-number-{index}");
            commands.register(&name, command(GREETER, vec![])).unwrap();
        }
        let list = commands.read("help").unwrap_err();
        assert!(list.len() > 2);
        assert!(list.iter().all(|line| line.len() <= 99), "{list:?}");
        assert_eq!(list.concat().matches("/command-number-").count(), 20);
    }

    #[test]
    fn a_name_stays_with_the_first_script_until_it_stops() {
        let mut commands = commands();
        let register =
            |commands: &mut Commands, owner| commands.register("BEST", command(owner, vec![]));
        assert_eq!(
            register(&mut commands, MARSHAL),
            Err(Refusal::Taken(GREETER))
        );
        assert_eq!(register(&mut commands, GREETER), Ok(()));
        commands.forget(GREETER);
        assert_eq!(register(&mut commands, MARSHAL), Ok(()));
        assert_eq!(commands.read("best").unwrap().owner, MARSHAL);
    }

    #[test]
    fn refuses_what_players_cannot_write_or_read() {
        let word = |name: &str| argument(name, ArgumentKind::WORD);
        let text = |name: &str| argument(name, ArgumentKind::TEXT);
        let fails = |name: &str, arguments| {
            let result = Commands::default().register(name, command(GREETER, arguments));
            match result {
                Err(Refusal::Failed(reason)) => reason,
                other => panic!("{name}: {other:?}"),
            }
        };
        for name in ["", "two words", "/best", "b\u{e4}st", &"x".repeat(21)] {
            assert!(fails(name, vec![]).contains("is not 1 to 20 letters"));
            assert!(fails("best", vec![word(name)]).contains("is not 1 to 20 letters"));
        }
        assert!(fails("best", vec![argument("a", ArgumentKind(3))]).contains("ArgumentKind(3)"));
        for own in ["Help", "vote"] {
            assert!(fails(own, vec![]).contains("krp-server's own"));
        }
        assert!(fails("best", vec![word("a"), word("a")]).contains("two arguments"));
        assert!(fails("best", vec![text("a"), word("b")]).contains("nothing can follow"));
        assert!(fails("best", vec![optional(word("a")), word("b")]).contains("only optional"));
        let many = (0..9).map(|index| word(&index.to_string())).collect();
        assert!(fails("best", many).contains("at most 8"));
        let long = (0..6).map(|index| word(&format!("{index:020}"))).collect();
        assert!(fails("best", long).contains("more than 99 bytes"));
        let mut command = command(GREETER, vec![]);
        command.help = "two\nlines".into();
        assert!(Commands::default().register("best", command).is_err());
    }

    #[test]
    fn everything_behind_a_slash_is_a_command() {
        assert_eq!(behind_slash("/best").unwrap(), "best");
        assert_eq!(behind_slash("  /ban 7 ").unwrap(), "ban 7");
        // Only a changed game sends these
        assert_eq!(behind_slash("/ban\u{7}7\r\nx").unwrap(), "ban 7  x");
        // A typing error must not show it to all
        assert_eq!(behind_slash("/ ban 7").unwrap(), "ban 7");
        assert_eq!(behind_slash("/").unwrap(), "");
        for line in ["", "best", "and/or"] {
            assert_eq!(behind_slash(line), None, "{line:?}");
        }
    }

    #[test]
    fn a_player_can_write_only_a_few_commands_at_once() {
        let start = Instant::now();
        let mut allowance = Allowance::new(start);
        let mut count = |seconds| {
            let now = start + Duration::from_secs(seconds);
            (0..1000).filter(|_| allowance.take(now)).count()
        };
        assert_eq!(count(0), 5);
        assert_eq!(count(2), 2);
        // A long rest doesn't add up
        assert_eq!(count(3600), 5);
    }
}
