//! Follows a command line and judges each thing it runs.

use std::collections::HashMap;

use super::ground::{Change, Ground, program, worktree_is_ours};
use super::place::Place;
use super::syntax::{self, Command, Dialect, Part, Script, Step, Word};
use super::{Decision, git, hosting, powershell, programs};
use shells::{inner_script, joined};

mod shells;

/// Scripts inside scripts, as in `bash -c "bash -c ..."`.
const MAX_DEPTH: usize = 6;
const MAX_SHOWN: usize = 80;

/// One word of a command, after the variables.
#[derive(Clone, Debug, Default)]
pub(super) struct Arg {
    pub(super) text: String,
    /// What comes after `text` depends on something only known by running it.
    pub(super) cut: bool,
}

impl Arg {
    /// Empty when too little is known.
    pub(super) fn path(&self) -> Option<&str> {
        let nothing = self.text.is_empty() || (self.cut && self.text == "/");
        (!nothing).then_some(self.text.as_str())
    }
}

/// What a command does to the files.
pub(super) enum Effect {
    Reads,
    /// Only to these.
    Changes(Vec<(Arg, Change)>),
    /// Possibly to anything in the folder.
    RunsIn(Place),
    Known(Decision),
}

/// What one command leaves to the next.
#[derive(Clone)]
pub(super) struct State {
    pub(super) folder: Place,
    previous: Option<Place>,
    /// `None` when only known by running it.
    variables: HashMap<String, Option<String>>,
    /// The branch, when an earlier command switched to it.
    pub(super) switched: Option<String>,
}

pub(super) fn judge(ground: &Ground<'_>, text: &str, dialect: Dialect, folder: &Place) -> Decision {
    let mut state = State {
        folder: folder.clone(),
        previous: None,
        variables: HashMap::new(),
        switched: None,
    };
    judge_text(ground, text, dialect, &mut state, 0)
}

fn judge_text(
    ground: &Ground<'_>,
    text: &str,
    dialect: Dialect,
    state: &mut State,
    depth: usize,
) -> Decision {
    let parsed = (depth < MAX_DEPTH)
        .then(|| syntax::parse(text, dialect))
        .flatten();
    match parsed {
        Some(parsed) => Judge {
            ground,
            dialect,
            inputs: &parsed.inputs,
            depth,
        }
        .script(&parsed.script, state),
        None => unreadable(ground, text),
    }
}

/// Without understanding it, only what is clearly there is refused.
fn unreadable(ground: &Ground<'_>, text: &str) -> Decision {
    let words: Vec<_> = text.split_whitespace().collect();
    let has = |pair: [&str; 2]| words.windows(2).any(|words| words == pair);
    if ["add", "move", "remove", "prune"]
        .iter()
        .any(|action| has(["worktree", action]))
    {
        worktree_is_ours(ground)
    } else if !ground.has_worktree() {
        Decision::NeedsWorktree
    } else if has(["git", "push"]) || has(["pr", "create"]) || has(["pr", "merge"]) {
        Decision::Ask(format!(
            "O agente vai publicar mudanças no remoto com `{}`.",
            shorten(text)
        ))
    } else {
        Decision::Allow
    }
}

struct Judge<'a> {
    ground: &'a Ground<'a>,
    dialect: Dialect,
    inputs: &'a [String],
    depth: usize,
}

impl Judge<'_> {
    fn script(&self, script: &Script, state: &mut State) -> Decision {
        let mut decision = Decision::Allow;
        for item in script {
            let before = item.isolated.then(|| state.clone());
            decision = decision.and(match &item.step {
                Step::Command(command) => self.command(command, state),
                Step::Group(script) => self.script(script, state),
            });
            if let Some(before) = before {
                *state = before;
            }
        }
        decision
    }

    fn command(&self, command: &Command, state: &mut State) -> Decision {
        let mut decision = Decision::Allow;
        for script in &command.inner {
            decision = decision.and(self.script(script, &mut state.clone()));
        }
        let outputs = command.outputs.iter();
        let outputs: Vec<_> = outputs
            .map(|word| self.expand(word, state))
            .filter(|output| !discards(output))
            .map(|output| (output, Change::Write))
            .collect();
        if !outputs.is_empty() {
            decision = decision.and(self.apply(Effect::Changes(outputs), "", state));
        }

        let mut words = command.words.as_slice();
        if self.dialect == Dialect::PowerShell {
            if let Some((name, value)) = powershell::assignment(words) {
                let known = match value {
                    [only] => Some(self.expand(only, state)).filter(|value| !value.cut),
                    _ => None,
                };
                let known = known.map(|value| value.text);
                state.variables.insert(name.to_lowercase(), known);
                words = value;
            }
            if powershell::is_expression(words) {
                return decision;
            }
        } else {
            while let Some((name, value)) = words.first().and_then(assignment) {
                let value = self.expand(&value, state);
                let value = (!value.cut).then_some(value.text);
                state.variables.insert(name, value);
                words = &words[1..];
            }
        }
        let args: Vec<_> = words.iter().map(|word| self.expand(word, state)).collect();
        if args.is_empty() {
            return decision;
        }
        let input = command.input.and_then(|input| self.inputs.get(input));
        decision.and(self.invoke(&args, input.map(String::as_str), state))
    }

    fn expand(&self, word: &Word, state: &State) -> Arg {
        let mut arg = Arg::default();
        for part in &word.parts {
            let known = match part {
                Part::Text(text) => Some(text.clone()),
                Part::Variable(name) => self.variable(name, state),
                Part::Unknown => None,
            };
            let Some(known) = known else {
                arg.cut = true;
                break;
            };
            arg.text.push_str(&known);
        }
        arg
    }

    fn variable(&self, name: &str, state: &State) -> Option<String> {
        let machine = self.ground.machine;
        let name = match self.dialect {
            Dialect::Posix => name.to_owned(),
            Dialect::PowerShell => name.to_lowercase(),
        };
        if let Some(value) = state.variables.get(&name) {
            return value.clone();
        }
        match name.as_str() {
            "HOME" | "home" | "USERPROFILE" | "env:userprofile" | "env:home" => {
                Some(machine.home.clone())
            }
            "PWD" | "pwd" => Some(machine.show(&state.folder)),
            // Where PowerShell throws output away.
            "null" => Some("nul".into()),
            "OLDPWD" => Some(machine.show(state.previous.as_ref()?)),
            "TMPDIR" | "TMP" | "TEMP" | "env:temp" | "env:tmp" => machine.temp.first().cloned(),
            _ => None,
        }
    }

    /// Runs a program with its arguments.
    fn invoke(&self, args: &[Arg], input: Option<&str>, state: &mut State) -> Decision {
        let shown = shorten(
            &args
                .iter()
                .map(|arg| arg.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        );
        let Some((first, rest)) = args.split_first() else {
            return Decision::Allow;
        };
        if first.cut {
            return self.apply(Effect::RunsIn(state.folder.clone()), &shown, state);
        }
        let mut name = program(&first.text, self.ground.machine);
        if self.dialect == Dialect::PowerShell {
            name = powershell::canonical(&name);
        }
        if let Some(inner) = programs::wrapped(&name, rest) {
            return self.invoke(inner, input, state);
        }
        let effect = match name.as_str() {
            "cd" | "chdir" | "pushd" => {
                self.go(rest, state);
                Effect::Reads
            }
            "popd" => {
                if let Some(previous) = state.previous.take() {
                    state.folder = previous;
                }
                Effect::Reads
            }
            "eval" | "invoke-expression" => match joined(rest) {
                Some(text) => {
                    return judge_text(self.ground, &text, self.dialect, state, self.depth + 1);
                }
                None => Effect::RunsIn(state.folder.clone()),
            },
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish" | "powershell" | "pwsh" | "cmd" => {
                match inner_script(&name, rest, input) {
                    Some((text, dialect)) => {
                        let mut state = state.clone();
                        let depth = self.depth + 1;
                        return judge_text(self.ground, &text, dialect, &mut state, depth);
                    }
                    None if programs::only_asks_version(&name, rest) => Effect::Reads,
                    None => Effect::RunsIn(state.folder.clone()),
                }
            }
            "find" => return self.find(rest, &shown, state),
            "git" => git::effect(self.ground, rest, state),
            "gh" | "glab" => hosting::effect(&name, rest, state),
            _ => programs::effect(self.ground, &name, rest, state),
        };
        self.apply(effect, &shown, state)
    }

    fn apply(&self, effect: Effect, shown: &str, state: &State) -> Decision {
        match effect {
            Effect::Reads => Decision::Allow,
            Effect::Known(decision) => decision,
            Effect::Changes(_) | Effect::RunsIn(_) if !self.ground.has_worktree() => {
                Decision::NeedsWorktree
            }
            Effect::Changes(changes) => {
                let mut decision = Decision::Allow;
                for (arg, change) in changes {
                    if let Some(path) = arg.path() {
                        let place = self.ground.machine.place(path, &state.folder);
                        decision = decision.and(self.ground.change(&place, change));
                    }
                }
                decision
            }
            Effect::RunsIn(folder) => self.ground.run(shown, &folder),
        }
    }

    fn go(&self, args: &[Arg], state: &mut State) {
        let target = args.iter().find(|arg| {
            arg.text == "-" || !(arg.text.starts_with('-') || arg.text.eq_ignore_ascii_case("/d"))
        });
        let folder = match target {
            Some(arg) if arg.text == "-" => state.previous.clone(),
            Some(arg) => arg
                .path()
                .map(|path| self.ground.machine.place(path, &state.folder)),
            None => Some(self.ground.machine.place("~", &state.folder)),
        };
        if let Some(folder) = folder {
            state.previous = Some(std::mem::replace(&mut state.folder, folder));
            state.switched = None;
        }
    }

    fn find(&self, args: &[Arg], shown: &str, state: &mut State) -> Decision {
        let expression = args
            .iter()
            .position(|arg| arg.text.starts_with(['-', '(', '!']))
            .unwrap_or(args.len());
        let (roots, expression) = args.split_at(expression);
        let here = [Arg {
            text: ".".into(),
            cut: false,
        }];
        let roots = if roots.is_empty() { &here } else { roots };

        let mut decision = Decision::Allow;
        let mut rest = expression;
        while let Some((option, after)) = rest.split_first() {
            rest = after;
            match option.text.as_str() {
                "-delete" => {
                    let removed = roots.iter().map(|root| (root.clone(), Change::Write));
                    let effect = Effect::Changes(removed.collect());
                    decision = decision.and(self.apply(effect, shown, state));
                }
                "-exec" | "-execdir" | "-ok" | "-okdir" => {
                    let end = after
                        .iter()
                        .position(|arg| arg.text == ";" || arg.text == "+")
                        .unwrap_or(after.len());
                    for root in roots {
                        let inner = after[..end].iter().map(|arg| {
                            if arg.text == "{}" {
                                root.clone()
                            } else {
                                arg.clone()
                            }
                        });
                        let inner: Vec<_> = inner.collect();
                        decision = decision.and(self.invoke(&inner, None, &mut state.clone()));
                    }
                    rest = &after[end..];
                }
                "-fprint" | "-fprint0" | "-fprintf" | "-fls" => {
                    let output = after.first().cloned().unwrap_or_default();
                    let effect = Effect::Changes(vec![(output, Change::Write)]);
                    decision = decision.and(self.apply(effect, shown, state));
                }
                _ => {}
            }
        }
        decision
    }
}

/// `NAME=value` before a command.
fn assignment(word: &Word) -> Option<(String, Word)> {
    let (Part::Text(first), rest) = word.parts.split_first()? else {
        return None;
    };
    let (name, value) = first.split_once('=')?;
    let valid = |next: char| next.is_ascii_alphanumeric() || next == '_';
    if name.is_empty() || name.starts_with(|next: char| next.is_ascii_digit()) {
        return None;
    }
    if !name.chars().all(valid) {
        return None;
    }
    let mut parts = vec![Part::Text(value.into())];
    parts.extend(rest.iter().map(|part| match part {
        Part::Text(text) => Part::Text(text.clone()),
        Part::Variable(name) => Part::Variable(name.clone()),
        Part::Unknown => Part::Unknown,
    }));
    Some((
        name.into(),
        Word {
            parts,
            quoted: word.quoted,
        },
    ))
}

fn discards(output: &Arg) -> bool {
    let text = output.text.to_lowercase();
    matches!(
        text.as_str(),
        "/dev/null" | "/dev/stdout" | "/dev/stderr" | "/dev/tty" | "nul" | "nul:"
    ) || text.starts_with("/dev/fd/")
}

/// One line, short enough for a question.
pub(super) fn shorten(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MAX_SHOWN {
        return line;
    }
    let start: String = line.chars().take(MAX_SHOWN - 1).collect();
    format!("{}…", start.trim_end())
}
