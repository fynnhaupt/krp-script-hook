## Project

krp-script-hook: a script hook for [Kart Racing Pro](https://www.kartracing-pro.com), in the spirit of Script Hook V for GTA V. It loads into the game and runs scripts that others write against its SDK.

## Stack

Cargo workspace, Rust stable, Windows (Kart Racing Pro runs only there).

- Tooling: `rustfmt`, `clippy`, `cargo-audit`
- Hook and scripts talk over a C ABI (`extern "C"`): Rust has no stable ABI between separately compiled DLLs

## Layout

- `Cargo.toml` — the workspace: members are listed by path, not by glob (knope requires it), so add a new crate there; shared package fields and lints live here, so crates inherit them (`edition.workspace = true`, `[lints] workspace = true`). Each crate keeps its own `version`, which knope bumps
- `.cargo/config.toml` — links the C runtime into every DLL, as players' PCs may lack it
- `knope.toml` — [knope](https://knope.tech)'s config: one package per released crate, each versioned and released on its own, with its changelog in `crates/<crate>/CHANGELOG.md`. Record a user-facing change with `knope document-change`, which adds a change file under `.changeset/`; the Deploy workflow does the rest
- `crates/hook/` — `krp-script-hook`: the `cdylib` that Kart Racing Pro loads; hooks into the game and loads the scripts. Also built as an `rlib`, so integration tests in `tests/` can use it; `examples/` holds the scripts they load. Not published
- `crates/host/` — `krp-script-hook-host`: what both hooks share, such as loading and calling scripts, the crash guard, the log, the way into the game and the messages between both hooks. Not released itself: a change that users notice needs a change file for both hooks
- `crates/server/` — `krp-script-hook-server`: the launcher `krp-server.exe` and the server hook `krp_server_hook.dll`, which run server scripts on a dedicated server. `examples/` holds what its tests load, with a stand-in for the game. Not published
- `crates/probe/` — `krp-script-hook-probe`: a test plugin that drives the game without a player, for runtime checks; `probe.ps1` builds, installs and talks to it. `track/` builds the test track with Blender and drives it. Not published and not released, so not in `knope.toml`
- `crates/sdk/` — `krp-script-hook-sdk`: the library that scripts depend on; a safe Rust API over the hook's C interface, which is its `abi` module and shared with the hook; its `server` module is the same for server scripts. `examples/` holds example scripts
- `docs/` — conventions and the glossary, and later decisions and research findings (`docs/research/`)
- `docs/wiki/` — the pages of the GitHub wiki, which explain the SDK to script authors. A change to the SDK that they notice needs its page changed too. `crates/sdk/src/wiki.rs` compiles their Rust code with the doc tests: a new page with Rust code goes into its list, and every page into `_Sidebar.md`
- `.agents/skills/` — the workflow skills from `fynnhaupt/skills`, REA's `reverse-engineer-anything` from `morluto/rea`, and this project's own `research`, mirrored in `.claude/skills/`; `skills-lock.json` pins all but `research`. Update both folders together
- `.github/workflows/check.yaml` — the Check workflow: rustfmt on Linux, Clippy and the tests on Windows, on every PR
- `.github/workflows/deploy.yaml` — the Deploy workflow, on every push to `main`: `knope release` creates a GitHub release for every crate version without a tag (the hook's with `krp_script_hook.dlo`, the server hook's with `krp-server.zip`, both built on Windows), the SDK is published to crates.io (trusted publishing via OIDC, environment `Deploy`) if its version isn't there, and while change files wait, `knope prepare-release` opens or updates the release PR `chore/prepare-releases`
- `.github/workflows/audit.yaml` — the Audit workflow: `cargo audit` on every push to `main` and daily
- `.github/workflows/wiki.yaml` — the Wiki workflow: copies `docs/wiki/` into the GitHub wiki on every push to `main` that changes it, and overwrites edits made there
- `.github/workflows/agent.yaml` — the Agent workflow: runs `/to-pr` on ready tasks, `/rework-pr` on PRs labelled `status: rework-needed`, and `/cleanup` after a merge

## Commands

Run from the root:

| Command                                                 | Purpose                          |
| ------------------------------------------------------- | -------------------------------- |
| `cargo build --workspace`                               | Build every crate                |
| `cargo test --workspace`                                | Run the tests                    |
| `cargo fmt --all --check`                               | rustfmt check                    |
| `cargo fmt --all`                                       | rustfmt                          |
| `cargo clippy --workspace --all-targets -- -D warnings` | Clippy, zero warnings allowed    |
| `cargo audit`                                           | Check dependencies against RustSec |
| `crates\probe\probe.ps1 start` / `send` / `stop`         | Run the game without a player; `-Name` runs several at once |
| `crates\probe\probe.ps1 send 'peek kart+0x24D50 f32'` | Read, write, call and trace inside the running game; all commands in `crates/probe/src/command.rs` |
| `crates\probe\probe.ps1 start -Scripts hello` | Run the game with the hook and these example scripts |
| `target\release\krp-server.exe <server folder> --private` | Run a dedicated server with its scripts, after `cargo build --release -p krp-script-hook-server`. Without `--private` it announces itself to the public list; `--no-player-scripts` forbids scripts of players |
| `crates\probe\probe.ps1 track` / `lap`                  | Build and install the test track, drive laps on it |

For one crate, use `-p <crate>` instead of `--workspace`.

The Check workflow runs the rustfmt check, Clippy and the tests on every PR; run all three before calling a change done.

## Conventions

- Before starting any work, read [docs/CONVENTIONS.md](docs/CONVENTIONS.md) and follow its pointers.
