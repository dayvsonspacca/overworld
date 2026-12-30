//! The rules of `git`.

use super::Decision;
use super::args::Args;
use super::command::{Arg, Effect, State, shorten};
use super::ground::{Change, Ground, Zone, worktree_is_ours};
use super::place::Place;

/// The branches that only the user changes.
const DEFAULT: [&str; 2] = ["main", "master"];

pub(super) fn effect(ground: &Ground<'_>, args: &[Arg], state: &mut State) -> Effect {
    let mut folder = state.folder.clone();
    let mut rest = args;
    let (command, args) = loop {
        let Some((first, after)) = rest.split_first() else {
            return Effect::Reads;
        };
        let value = |name: &str| match first.text.strip_prefix(name)?.strip_prefix('=') {
            Some(value) => Some((value.to_owned(), after)),
            None if first.text == name => {
                let (value, after) = after.split_first()?;
                Some((value.text.clone(), after))
            }
            None => None,
        };
        if let Some((path, after)) = value("-C").or_else(|| value("--work-tree")) {
            if !path.is_empty() {
                folder = ground.machine.place(&path, &folder);
            }
            rest = after;
        } else if let Some((path, after)) = value("--git-dir") {
            let path = path.strip_suffix(".git").unwrap_or(&path);
            folder = ground.machine.place(path, &folder);
            rest = after;
        } else if let Some((_, after)) = value("-c").or_else(|| value("--namespace")) {
            rest = after;
        } else if matches!(&*first.text, "--version" | "--help" | "-v" | "-h") {
            return Effect::Reads;
        } else if first.text.starts_with('-') {
            rest = after;
        } else {
            break (first.text.as_str(), after);
        }
    };
    Git {
        ground,
        folder,
        args: Args::of(args),
    }
    .effect(command, state)
}

struct Git<'a> {
    ground: &'a Ground<'a>,
    folder: Place,
    args: Args<'a>,
}

impl Git<'_> {
    fn effect(&self, command: &str, state: &mut State) -> Effect {
        match command {
            "worktree" => {
                return match self.word(0).as_str() {
                    "" | "list" => Effect::Reads,
                    _ => Effect::Known(worktree_is_ours(self.ground)),
                };
            }
            "push" if self.args.has(&["-n", "--dry-run"]) => return Effect::Reads,
            "push" => return Effect::Known(Decision::Ask(self.push(state))),
            "add" | "stage" | "commit" | "update-index" if self.adds_dotenv(command) => {
                return Effect::Known(Decision::Deny(
                    "The `.env` file is never sent, because each computer has its own. Add only the other files."
                        .into(),
                ));
            }
            _ => {}
        }
        if let Some(output) = self.args.option(&["--output"])
            && matches!(command, "diff" | "log" | "show")
        {
            return Effect::Changes(vec![(output, Change::Write)]);
        }
        if self.reads(command) {
            return Effect::Reads;
        }
        match command {
            "config" if self.args.has(&["--global", "--system"]) => {
                return Effect::Known(Decision::Ask(
                    "The agent is about to change the Git settings of this computer.".into(),
                ));
            }
            "clone" | "init" => {
                let valued = ["-b", "--branch", "--depth", "-o", "--origin", "--template"];
                let mut free = self.args.free(&valued);
                let target = usize::from(command == "clone");
                if free.len() > target {
                    return Effect::Changes(vec![(free.swap_remove(target), Change::Write)]);
                }
            }
            _ => {}
        }
        if self.ground.zone(&self.folder) == Zone::Worktree
            && let Some(branch) = self.changed_default(command, state)
        {
            return Effect::Known(Decision::Ask(format!(
                "The agent is about to change the branch {branch} with `git {}`.",
                shorten(&format!("{command} {}", self.words(&[]).join(" "))).trim_end()
            )));
        }
        self.follow_switch(command, state);
        Effect::RunsIn(self.folder.clone())
    }

    fn words(&self, valued: &[&str]) -> Vec<String> {
        let free = self.args.free(valued).into_iter();
        free.map(|arg| arg.text).collect()
    }

    fn word(&self, at: usize) -> String {
        self.words(&[]).into_iter().nth(at).unwrap_or_default()
    }

    fn reads(&self, command: &str) -> bool {
        const ALWAYS: &[&str] = &[
            "status",
            "log",
            "diff",
            "show",
            "blame",
            "annotate",
            "ls-files",
            "ls-tree",
            "ls-remote",
            "grep",
            "rev-parse",
            "rev-list",
            "describe",
            "shortlog",
            "cat-file",
            "merge-base",
            "name-rev",
            "for-each-ref",
            "show-ref",
            "show-branch",
            "whatchanged",
            "cherry",
            "count-objects",
            "var",
            "version",
            "help",
            "check-ignore",
            "check-attr",
            "diff-tree",
            "diff-index",
            "diff-files",
            "range-diff",
            "fsck",
            "verify-commit",
            "verify-tag",
            "merge-tree",
        ];
        let words = self.words(&[]);
        let word = |at: usize| words.get(at).map_or("", String::as_str);
        match command {
            _ if ALWAYS.contains(&command) || self.args.has(&["--help"]) => true,
            "branch" => {
                let lists = [
                    "-l",
                    "--list",
                    "--contains",
                    "--no-contains",
                    "--merged",
                    "--no-merged",
                    "--points-at",
                    "--show-current",
                ];
                let options = self.args.all.iter().map(|arg| arg.text.as_str());
                self.args.has(&lists)
                    || (words.is_empty()
                        && options.clone().all(|option| {
                            [
                                "-a",
                                "-r",
                                "-v",
                                "-vv",
                                "-av",
                                "-avv",
                                "-rv",
                                "--all",
                                "--remotes",
                            ]
                            .contains(&option)
                                || ["--sort", "--format", "--color", "--column", "--no-color"]
                                    .iter()
                                    .any(|start| option.starts_with(start))
                        }))
            }
            "tag" => {
                words.is_empty()
                    || self.args.has(&[
                        "-l",
                        "--list",
                        "-n",
                        "--contains",
                        "--points-at",
                        "--merged",
                        "--sort",
                    ])
            }
            "remote" => matches!(word(0), "" | "show" | "get-url"),
            "stash" => matches!(word(0), "list" | "show"),
            "notes" => matches!(word(0), "" | "list" | "show"),
            "reflog" => matches!(word(0), "" | "show" | "exists") || word(0).starts_with("HEAD"),
            "submodule" => matches!(word(0), "" | "status" | "summary"),
            "bisect" => matches!(word(0), "log" | "view"),
            "symbolic-ref" => words.len() == 1 && !self.args.has(&["-d", "--delete"]),
            // Only brings what is new. No file nor local branch changes.
            "fetch" => !words
                .iter()
                .any(|word| word.contains(':') && !word.contains("//")),
            "config" => {
                let gets = [
                    "-l",
                    "--list",
                    "--get",
                    "--get-all",
                    "--get-regexp",
                    "--get-urlmatch",
                ];
                let changes = [
                    "--unset",
                    "--unset-all",
                    "--add",
                    "--replace-all",
                    "-e",
                    "--edit",
                ];
                self.args.has(&gets)
                    || matches!(word(0), "list" | "get")
                    || (words.len() == 1 && !self.args.has(&changes))
            }
            _ => false,
        }
    }

    /// Which of the default branches the command changes, if it does.
    fn changed_default(&self, command: &str, state: &State) -> Option<String> {
        let default = |name: &str| {
            let name = name.strip_prefix("refs/heads/").unwrap_or(name);
            DEFAULT.contains(&name).then(|| name.to_owned())
        };
        match command {
            "merge" | "commit" | "rebase" | "reset" | "cherry-pick" | "revert" | "am" | "pull" => {
                default(&self.branch(state)?)
            }
            "update-ref" => default(&self.word(0)),
            "fetch" => self.words(&[]).iter().find_map(|word| {
                let (_, target) = word.split_once(':')?;
                default(target)
            }),
            "branch" => {
                let moves = [
                    "-m", "-M", "--move", "-c", "-C", "--copy", "-d", "-D", "--delete",
                ];
                let words = self.words(&["-u"]);
                if self.args.has(&moves) {
                    words.iter().find_map(|word| default(word))
                } else if self.args.has(&["-f", "--force"]) {
                    default(words.first()?)
                } else {
                    None
                }
            }
            "checkout" | "switch" => {
                default(&self.args.option(&["-B", "-C", "--force-create"])?.text)
            }
            _ => None,
        }
    }

    fn branch(&self, state: &State) -> Option<String> {
        let switched = state.switched.clone();
        switched.or_else(|| self.ground.machine.branch(&self.folder))
    }

    /// Remembers the branch for the next commands of the same line.
    fn follow_switch(&self, command: &str, state: &mut State) {
        let new = [
            "-b",
            "-B",
            "-c",
            "-C",
            "--create",
            "--force-create",
            "--orphan",
        ];
        let files = self.args.all.iter().any(|arg| arg.text == "--");
        let here = self.ground.zone(&self.folder) == Zone::Worktree;
        if !matches!(command, "checkout" | "switch") || files || !here {
            return;
        }
        if let Some(name) = self.args.option(&new) {
            state.switched = Some(name.text);
        } else if let [name] = self.words(&[]).as_slice() {
            state.switched = Some(name.clone());
        }
    }

    fn push(&self, state: &State) -> String {
        let words = self.words(&["-o", "--push-option", "--repo"]);
        let (remote, references) = match words.split_first() {
            Some((remote, references)) => (remote.as_str(), references),
            None => ("the remote", &[][..]),
        };
        let current = || {
            let here = self.ground.zone(&self.folder) == Zone::Worktree;
            let known = state.switched.clone().filter(|_| here);
            known.or_else(|| self.ground.machine.branch(&self.folder))
        };
        let forced = self
            .args
            .has(&["-f", "--force", "--force-with-lease", "--mirror"])
            || references.iter().any(|name| name.starts_with('+'));
        let force = if forced {
            ", overwriting what is there"
        } else {
            ""
        };

        let short = |name: &str| {
            let name = name.trim_start_matches('+');
            name.strip_prefix("refs/heads/").unwrap_or(name).to_owned()
        };
        let deletes = self.args.has(&["-d", "--delete"]);
        let deleted = references.iter().find_map(|name| {
            let name = if deletes {
                name
            } else {
                name.strip_prefix(':')?
            };
            Some(short(name))
        });
        if let Some(name) = deleted {
            return format!("The agent is about to delete the branch {name} from {remote}.");
        }
        let what = match references {
            [] if self.args.has(&["--all", "--mirror"]) => "all branches".into(),
            [] if self.args.has(&["--tags"]) => "the tags".into(),
            [] => match current() {
                Some(name) => format!("the branch {name}"),
                None => "commits".into(),
            },
            [name] => match name.split_once(':') {
                Some((_, target)) => {
                    let target = short(target);
                    return format!(
                        "The agent is about to push commits to the branch {target} of {remote}{force}."
                    );
                }
                None if name == "HEAD" => {
                    current().map_or_else(|| "commits".into(), |name| format!("the branch {name}"))
                }
                None => format!("the branch {}", short(name)),
            },
            names => names.join(", "),
        };
        format!("The agent is about to push {what} to {remote}{force}.")
    }

    /// Whether a `.env` is named, or forced in together with everything else.
    fn adds_dotenv(&self, command: &str) -> bool {
        let valued = [
            "-m",
            "-F",
            "-C",
            "-c",
            "-t",
            "--message",
            "--file",
            "--author",
            "--date",
            "--chmod",
            "-am",
        ];
        let paths = self.words(&valued);
        let is_dotenv = |path: &String| {
            !path.starts_with(':')
                && path
                    .split(self.ground.machine.separators())
                    .any(|part| matches!(part, ".env" | ".env*"))
        };
        let everything = self.args.has(&["-A", "--all"])
            || paths
                .iter()
                .any(|path| matches!(path.as_str(), "." | "*" | ":/" | "./"));
        let forced = matches!(command, "add" | "stage")
            && self.args.all.iter().any(|arg| {
                arg.text == "--force"
                    || (arg.text.starts_with('-')
                        && !arg.text.starts_with("--")
                        && arg.text.contains('f'))
            });
        let all_flag = self.args.all.iter().any(|arg| {
            arg.text.starts_with('-') && !arg.text.starts_with("--") && arg.text.contains('A')
        });
        let removes = command == "update-index" && !self.args.has(&["--add"]);
        (!removes && paths.iter().any(is_dotenv)) || (forced && (everything || all_flag))
    }
}
