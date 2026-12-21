# krp-script-hook

<div>
  <a href="https://github.com/fynnhaupt/krp-script-hook/actions/workflows/audit.yaml">
    <img src="https://github.com/fynnhaupt/krp-script-hook/actions/workflows/audit.yaml/badge.svg" alt="Audit">
  </a>
</div>

## What is this?

A script hook for [Kart Racing Pro](https://www.kartracing-pro.com): it loads into the game and runs scripts that other people write against its SDK, in the spirit of Script Hook V for GTA V.

The project is at its start: the crates exist, but hold no code yet.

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
