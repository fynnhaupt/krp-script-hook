# krp-script-hook

<div>
  <a href="https://github.com/fynnhaupt/krp-script-hook/actions/workflows/audit.yaml">
    <img src="https://github.com/fynnhaupt/krp-script-hook/actions/workflows/audit.yaml/badge.svg" alt="Audit">
  </a>
</div>

## What is this?

A script hook for [Kart Racing Pro](https://www.kartracing-pro.com): it loads into the game and runs scripts that other people write against its SDK, in the spirit of Script Hook V for GTA V.

## Install

1. Download `krp_script_hook.dlo` from the [releases](https://github.com/fynnhaupt/krp-script-hook/releases) and put it into the `plugins` folder of Kart Racing Pro.
2. Put each script into a folder of its own, named with one word: `scripts\<name>\<name>.dll` in the game's folder. Only use scripts you trust: a script can do anything a program can.
3. Start the game. **F8** opens the console. `help` lists its commands; `start`, `stop` and `restart` control the scripts.

The log and the settings, such as the console's key, are in `Documents\PiBoSo\Kart Racing Pro\krp-script-hook`. The hook works with version `release14` of the game. With another one it loads nothing and says so on the screen, if the game still accepts the plugin.

## Write a script

```rust
use krp_script_hook_sdk::{Context, Result, Script, script};

struct Hello;

impl Script for Hello {
    fn load(context: &mut Context) -> Result<Self> {
        context.register_command("hello", "Says hello")?;
        Ok(Self)
    }

    fn command(&mut self, context: &mut Context, _name: &str, _arguments: &[String]) {
        context.log().info("Hello!");
    }
}

script!(Hello);
```

Make a library crate with `crate-type = ["cdylib"]` that depends on `krp-script-hook-sdk`, and add this as `.cargo/config.toml`, or the script loads only on PCs that have the Visual C++ runtime:

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
```

If a script crashes, the hook switches it off and the game goes on. The [examples](crates/sdk/examples) show what scripts can do.

## Crates

The repository is a Cargo workspace; every crate lives in `crates/`:

| Crate                                  | What it is                                                                          |
| -------------------------------------- | ----------------------------------------------------------------------------------- |
| [`krp-script-hook`](crates/hook)       | The DLL that Kart Racing Pro loads: it hooks into the game and loads the scripts    |
| [`krp-script-hook-sdk`](crates/sdk)    | The library that scripts build against: a safe Rust API over the hook's C interface |

## Development

Requires [Rust](https://www.rust-lang.org/tools/install) (stable) with `rustfmt` and `clippy`. Kart Racing Pro runs on Windows, so build and test the hook on Windows.

Run these from the root to cover every crate:

| Command                                                      | What it does                        |
| ------------------------------------------------------------ | ----------------------------------- |
| `cargo build --workspace`                                    | Build every crate                   |
| `cargo test --workspace`                                     | Run the tests                       |
| `cargo fmt --all --check`                                    | Check formatting with rustfmt       |
| `cargo fmt --all`                                            | Fix formatting with rustfmt         |
| `cargo clippy --workspace --all-targets -- -D warnings`      | Lint with Clippy, no warnings       |
| `cargo audit`                                                | Check dependencies against RustSec  |

To run a command for one crate, use `-p <crate>` instead of `--workspace`. `cargo audit` needs `cargo install cargo-audit` first.

## Workflow

Work is planned as GitHub issues: a spec per outcome, split into tasks. The skills in [`.agents/skills`](.agents/skills) take it from there (`/scope`, `/to-spec`, `/to-tasks`, `/to-pr`), and the Agent workflow builds ready tasks on its own. See [docs/conventions/git.md](docs/conventions/git.md) for branches, PRs and labels.

## License

[MIT](LICENSE)
