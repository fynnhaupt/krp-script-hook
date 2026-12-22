//! A server script for a version of the interface that no server hook has.

use krp_script_hook_sdk::abi::Version;

static VERSION: Version = Version {
    major: 0,
    minor: 9999,
};

#[unsafe(no_mangle)]
extern "C" fn krp_script_hook_server_script() -> *const Version {
    &VERSION
}
