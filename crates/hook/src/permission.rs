//! Whether scripts run: on somebody's server only if its server hook allows them. Why:
//! `docs/decisions/0007-let-the-server-allow-scripts.md`.

use std::cell::{Cell, RefCell};

use krp_script_hook_host::channel::{self, Permission};
use krp_script_hook_host::scripts;

use crate::state::{self, Connection};
use crate::{events, game, host, log};

/// The session message that the game has just got: kind, sub kind and data, and the size of all.
const MESSAGE: usize = 0x12393D8;
const MESSAGE_SIZE: usize = 0x1239950;
const HEAD: usize = 8;
/// A packet has no room for more.
const MOST_BYTES: usize = 1400;

/// Why scripts are off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    NoServerHook,
    Forbidden,
}

impl Reason {
    fn text(self) -> &'static str {
        match self {
            Self::NoServerHook => {
                "Scripts are off on this server: it runs without the server hook of krp-script-hook."
            }
            Self::Forbidden => "Scripts are off on this server: the server forbids them.",
        }
    }
}

/// Follows the connection, and decides from it and from what the server says.
struct Gate {
    permission: Option<Permission>,
    is_open: bool,
    /// The player knows why scripts are off on this server
    is_told: bool,
}

impl Default for Gate {
    /// As the game starts: in the menus.
    fn default() -> Self {
        Self {
            permission: None,
            is_open: true,
            is_told: false,
        }
    }
}

impl Gate {
    /// Returns what the player has to be told now.
    fn step(&mut self, now: Connection) -> Option<Reason> {
        match now {
            Connection::None | Connection::Alone => *self = Self::default(),
            Connection::Joining => {
                *self = Self {
                    is_open: false,
                    ..Self::default()
                }
            }
            Connection::Loading | Connection::Joined => {
                self.is_open = self.permission == Some(Permission::Allowed);
            }
            // The player still is where he was
            Connection::Lost => {}
        }
        // The server says it before the player has loaded, so nothing comes after that
        if now != Connection::Joined || self.is_open || self.is_told {
            return None;
        }
        self.is_told = true;
        Some(match self.permission {
            Some(_) => Reason::Forbidden,
            None => Reason::NoServerHook,
        })
    }
}

thread_local! {
    static GATE: RefCell<Gate> = RefCell::default();
    static ARE_RUNNING: Cell<bool> = const { Cell::new(false) };
    /// Scripts were stopped that would run if the server allowed them
    static ARE_WAITING: Cell<bool> = const { Cell::new(false) };
}

/// Starts the scripts with the game.
pub fn start() {
    ARE_RUNNING.set(true);
    host::start_all();
}

/// The game is about to read a session message.
pub fn receive() {
    // SAFETY: static data, and the main thread is in the event that the message came with.
    let (kind, sub, size) = unsafe {
        (
            game::read::<i32>(MESSAGE),
            game::read::<i32>(MESSAGE + 4),
            game::read::<i32>(MESSAGE_SIZE),
        )
    };
    if kind != channel::KIND || sub != Permission::SUB {
        return;
    }
    // SAFETY: as above; the place has room for the largest packet.
    let message = unsafe { game::read::<[u8; MOST_BYTES]>(MESSAGE) };
    let size = usize::try_from(size).unwrap_or(0).clamp(HEAD, MOST_BYTES);
    if let Some(permission) = Permission::decode(&message[HEAD..size]) {
        GATE.with_borrow_mut(|gate| gate.permission = Some(permission));
    }
}

/// Stops or starts the scripts if that has changed. Returns whether they run, and what the player
/// has to be told now.
pub fn frame() -> (bool, Option<&'static str>) {
    // Scripts can't be stopped while one is called
    if scripts::is_calling() {
        return (ARE_RUNNING.get(), None);
    }
    let connection = state::connection();
    let (is_open, reason) = GATE.with_borrow_mut(|gate| {
        let reason = gate.step(connection);
        (gate.is_open, reason)
    });
    if ARE_RUNNING.replace(is_open) != is_open {
        if is_open {
            host::start_all();
            // The permission can come late, when the event is already open
            events::tell_open();
        } else {
            if host::has_scripts() {
                log::info("joining a server: scripts are off until it allows them");
            }
            ARE_WAITING.set(host::stop_all());
        }
    }
    let reason = reason.filter(|_| ARE_WAITING.get());
    if let Some(reason) = reason {
        log::warning(reason.text());
    }
    (is_open, reason.map(Reason::text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Connection::{Alone, Joined, Joining, Loading, Lost};

    /// Goes through a connection; the server says something while the player loads.
    fn join(gate: &mut Gate, permission: Option<Permission>) -> Vec<(bool, Option<Reason>)> {
        let mut steps = vec![];
        for now in [Joining, Loading, Loading, Joined, Joined] {
            let reason = gate.step(now);
            steps.push((gate.is_open, reason));
            if now == Loading && permission.is_some() {
                gate.permission = permission;
            }
        }
        steps
    }

    const OFF: (bool, Option<Reason>) = (false, None);
    const ON: (bool, Option<Reason>) = (true, None);

    #[test]
    fn scripts_run_in_the_menus_and_alone() {
        let mut gate = Gate::default();
        for now in [Connection::None, Alone, Alone, Lost, Connection::None] {
            assert_eq!(gate.step(now), None);
            assert!(gate.is_open, "{now:?}");
        }
    }

    #[test]
    fn a_server_that_allows_scripts_gets_them_while_the_player_loads() {
        let steps = join(&mut Gate::default(), Some(Permission::Allowed));
        assert_eq!(steps, [OFF, OFF, ON, ON, ON]);
    }

    #[test]
    fn a_server_that_forbids_scripts_is_named_once() {
        let steps = join(&mut Gate::default(), Some(Permission::Forbidden));
        let told = (false, Some(Reason::Forbidden));
        assert_eq!(steps, [OFF, OFF, OFF, told, OFF]);
    }

    #[test]
    fn a_server_that_says_nothing_has_no_server_hook() {
        let steps = join(&mut Gate::default(), None);
        let told = (false, Some(Reason::NoServerHook));
        assert_eq!(steps, [OFF, OFF, OFF, told, OFF]);
    }

    #[test]
    fn the_permission_holds_when_the_event_starts_again() {
        let mut gate = Gate::default();
        join(&mut gate, Some(Permission::Allowed));
        for now in [Loading, Loading, Joined] {
            assert_eq!(gate.step(now), None);
            assert!(gate.is_open);
        }
    }

    #[test]
    fn a_refusal_is_not_told_again_when_the_event_starts_again() {
        let mut gate = Gate::default();
        join(&mut gate, None);
        assert_eq!(gate.step(Loading), None);
        assert_eq!(gate.step(Joined), None);
    }

    #[test]
    fn who_is_removed_keeps_what_the_server_said_until_he_leaves() {
        for permission in [None, Some(Permission::Allowed)] {
            let mut gate = Gate::default();
            join(&mut gate, permission);
            assert_eq!(gate.step(Lost), None);
            assert_eq!(gate.is_open, permission.is_some());
            gate.step(Connection::None);
            assert!(gate.is_open);
        }
    }

    #[test]
    fn a_refused_player_has_scripts_again() {
        let mut gate = Gate::default();
        gate.step(Joining);
        assert!(!gate.is_open);
        gate.step(Connection::None);
        assert!(gate.is_open);
    }

    #[test]
    fn the_next_server_has_to_allow_scripts_itself() {
        let mut gate = Gate::default();
        join(&mut gate, Some(Permission::Allowed));
        // Also without a moment in the menus
        let steps = join(&mut gate, None);
        assert_eq!(steps[3], (false, Some(Reason::NoServerHook)));
        assert!(steps.iter().all(|step| !step.0));
    }
}
