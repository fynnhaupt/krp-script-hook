//! A server script, which has no place in the game of a player.

use krp_script_hook_sdk::Result;
use krp_script_hook_sdk::server::{Context, Script};
use krp_script_hook_sdk::server_script;

struct ForServers;

impl Script for ForServers {
    fn load(_context: &mut Context) -> Result<Self> {
        Ok(Self)
    }
}

server_script!(ForServers);
