# Working on Overworld

Overworld is a desktop IDE for AI coding, in Rust with [Rune](https://github.com/anomalyco/rune).
Read `docs/specs/2026-12-30-produto.md` for the product and `docs/specs/2026-12-30-base.md` for the base. The spec wins over anything else. `docs/estado.md` says what is done, what is missing and what comes next: keep it up to date.

## Code organisation

| Crate | Owns | May depend on |
|---|---|---|
| `crates/core` | Domain types, rules, the `Command`/`Event` contract | nothing from this repo |
| `crates/git` | Worktrees, diffs, branches, merge, push | `core` |
| `crates/store` | SQLite persistence | `core` |
| `crates/agent` | ACP sessions, gate, and one folder per provider in `src/providers` | `core` |
| `crates/update` | The running version, new releases, replacing the program | nothing from this repo |
| `crates/engine` | Implements `core::engine::Engine` by composing the crates above | all but `app` |
| `crates/app` | Rune interface, tray, notifications, wiring | all |

- Only `crates/app` may import Rune.
- The interface talks to the rest only through `core::engine`. Change that contract only when a feature needs it.
- One responsibility per file. Split a file when it stops fitting in one read, around 400 lines.
- Code, comments, commits and every text in the interface in English, including errors, notices, notifications and demo data. Only the docs (`docs/`, `DESIGN.md`) are in Portuguese.
- Name no provider in the interface, comments or identifiers: say "the agent". A provider is named only in `core::model::Provider`, in `crates/agent/src/providers/` and in paths that have its name. A test checks it.
- What only holds for one agent (file names, protocol keys, tool names, environment) goes in its folder, as an answer of `Adapter` or `Backend`. Add to these traits only what an agent that exists needs.
- Write for the platform, not for one desktop: no code or text for a specific compositor or bar.
- No `unwrap` outside tests. Errors reach the user as an `Event`.
- Comment only what the code cannot say.

## Building without freezing the machine

The machine has 16 GB of RAM, mostly in use, and several threads may work at the same time.

- **Always** use `scripts/cargo.sh` instead of `cargo`. It allows one build at a time on the machine, under a hard 4 GB cap, and refuses to start when memory is short: then wait, never go around it.
- Never change `jobs`, `CARGO_TARGET_DIR` or profiles, and never create a worktree or another target folder.
- The first build of a worktree takes about 7 minutes. Give it a long timeout, or run it in the background.
- Build only your crate: `scripts/cargo.sh test -p overworld-git`. Never `--workspace`: at the end, test the crates that depend on what you changed.
- Prefer `check` while writing. Batch your edits, then build once.
- Do reading, research and anything else that is not a build in parallel with a running build.
- Never open the app window: it lands on the user's screen. Check the interface headlessly.
- Do not write large files to `/tmp`; it is in RAM.

## Checking the interface

```sh
target/debug/overworld --snap target/snaps/home.png --scene home --size 1280x800
target/debug/overworld --tree target/snaps/home.json --scene home
```

Then open the PNG and look at it. The Rune source of the pinned revision is in `~/.cargo/git/checkouts/rune-*/`; its source is the truth when docs disagree. Useful there: `docs/api-index.md`, `docs/kit-api-index.md`, `examples/`, `crates/rune-kit/examples/`.

## Git

- Work on the branch you are in. Never switch to `main`, merge or push: the user delivers.
- Other agents may commit here at the same time. Commit only your own files, by path: `git add <paths>` for new ones, then `git commit -m "..." -- <paths>`. Never `git add -A`, and never stash, reset, amend or switch branches.
- `Cargo.toml` and `Cargo.lock` at the root are shared: edit them in one quick step and commit right away.
- Conventional commits, small, each one compiling.

## Licences

Zed's source is GPL: read it to learn how a problem is solved, then write our own. Never copy from it.
