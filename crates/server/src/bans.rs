//! Who is banned until the server ends. The game's own ban goes by the network address and the port,
//! so it misses a player who comes back from another port; see `docs/research/network.md`. This one
//! goes by the licence as well.

use std::cell::RefCell;
use std::collections::HashSet;

use krp_script_hook_sdk::Text;

type Guid = Text<32>;

thread_local! {
    static BANNED: RefCell<HashSet<String>> = RefCell::default();
}

pub fn add(guid: Guid) {
    // Somebody without one would ban all others without one
    if !guid.is_empty() {
        BANNED.with_borrow_mut(|banned| banned.insert(guid.to_string()));
    }
}

pub fn is_banned(guid: Guid) -> bool {
    BANNED.with_borrow(|banned| banned.contains(&*guid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_banned_licence_is_refused() {
        add("AB12".into());
        add("".into());
        assert!(is_banned("AB12".into()));
        assert!(!is_banned("AB13".into()) && !is_banned("".into()));
    }
}
