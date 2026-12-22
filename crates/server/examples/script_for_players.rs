//! A script for players, which has no place on a server.

use krp_script_hook_sdk::{Context, Result, Script, script};

struct ForPlayers;

impl Script for ForPlayers {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self)
    }
}

script!(ForPlayers);
