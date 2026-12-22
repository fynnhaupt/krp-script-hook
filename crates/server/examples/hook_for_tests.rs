//! The server hook once more: the tests of the launcher need it as a DLL, and Cargo builds the
//! library as a DLL only outside `cargo test`.

pub use krp_server_hook::krp_server_init;
