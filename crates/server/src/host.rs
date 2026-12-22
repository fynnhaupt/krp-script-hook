//! The functions that server scripts get.

use std::path::Path;

use krp_script_hook_host::scripts::{self, Kind, api_folder, api_log, api_name};
use krp_script_hook_sdk::abi::ENTRY as PLAYER_ENTRY;
use krp_script_hook_sdk::server::abi::{self, Api};

pub use krp_script_hook_host::scripts::{frame, running, start_all, stop_all};

static API: Api = Api {
    version: abi::VERSION,
    log: api_log,
    name: api_name,
    folder: api_folder,
};

static KIND: Kind = Kind {
    version: abi::VERSION,
    entry: abi::ENTRY,
    api: (&raw const API).cast(),
    product: "krp-server",
    other: (
        PLAYER_ENTRY,
        "a script for players: it belongs into the scripts folder of a player's game",
    ),
    // A server script owns nothing in the server yet
    forget: |_| {},
};

/// Sets where the scripts are.
pub fn init(scripts_folder: &Path) {
    scripts::init(scripts_folder, &KIND);
}
