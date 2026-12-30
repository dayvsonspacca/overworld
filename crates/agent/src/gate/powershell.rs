//! What is particular to PowerShell. Its commands become those of the other rules.

use super::command::{Arg, Effect};
use super::ground::Change;
use super::syntax::{Part, Word};

/// `$name = value`.
pub(super) fn assignment(words: &[Word]) -> Option<(&str, &[Word])> {
    match words {
        [name, equals, value @ ..] if equals.plain() == Some("=") => match name.parts.as_slice() {
            [Part::Variable(name)] => Some((name, value)),
            _ => None,
        },
        _ => None,
    }
}

/// Something that only has a value, such as `$_.Name -eq 'a'`.
pub(super) fn is_expression(words: &[Word]) -> bool {
    let Some(first) = words.first() else {
        return true;
    };
    match first.parts.first() {
        Some(Part::Variable(_) | Part::Unknown) | None => true,
        Some(Part::Text(_)) if first.quoted => {
            words.len() == 1 || words[1].plain().is_some_and(is_operator)
        }
        Some(Part::Text(text)) => {
            let mut characters = text.chars();
            match characters.next() {
                // The property of a group before it.
                Some('.') => characters.next().is_some_and(char::is_alphabetic),
                Some('[') => !text.contains("::"),
                _ => text.parse::<f64>().is_ok(),
            }
        }
    }
}

fn is_operator(word: &str) -> bool {
    word.strip_prefix('-')
        .is_some_and(|name| name.len() > 1 && name.chars().all(char::is_alphabetic))
}

/// The full name of a command, in lower case.
pub(super) fn canonical(name: &str) -> String {
    let name = name.to_lowercase();
    match name.as_str() {
        "ri" | "rd" | "del" | "erase" | "rm" | "rmdir" => "remove-item",
        "copy" | "cp" | "cpi" => "copy-item",
        "move" | "mv" | "mi" => "move-item",
        "ren" | "rni" => "rename-item",
        "ni" | "mkdir" | "md" => "new-item",
        "sc" => "set-content",
        "ac" => "add-content",
        "clc" => "clear-content",
        "tee" => "tee-object",
        "set-location" | "sl" | "push-location" => "cd",
        "pop-location" => "popd",
        "iex" => "invoke-expression",
        "iwr" | "curl" | "wget" => "invoke-webrequest",
        "irm" => "invoke-restmethod",
        _ => return name,
    }
    .into()
}

/// `None` for what is not a command of PowerShell.
pub(super) fn effect(name: &str, args: &[Arg]) -> Option<Effect> {
    const VERBS: [&str; 14] = [
        "get-",
        "select-",
        "where-",
        "sort-",
        "measure-",
        "test-",
        "format-",
        "compare-",
        "convertto-",
        "convertfrom-",
        "resolve-",
        "split-",
        "join-",
        "write-",
    ];
    const READS: [&str; 41] = [
        "gci",
        "gc",
        "sls",
        "select",
        "where",
        "?",
        "%",
        "foreach-object",
        "foreach",
        "sort",
        "measure",
        "ft",
        "fl",
        "gi",
        "gp",
        "group",
        "group-object",
        "compare",
        "diff",
        "cat",
        "ls",
        "dir",
        "type",
        "echo",
        "gcm",
        "gm",
        "gl",
        "out-string",
        "out-null",
        "out-host",
        "if",
        "while",
        "for",
        "do",
        "switch",
        "try",
        "return",
        "param",
        "function",
        "break",
        "continue",
    ];
    let write = |arg: Arg| (arg, Change::Write);
    let parameters = Parameters::of(args);
    Some(match name {
        "remove-item" => {
            let removed = parameters.paths().into_iter();
            Effect::Changes(removed.map(|arg| (arg, Change::Remove)).collect())
        }
        "set-content" | "add-content" | "clear-content" | "out-file" | "new-item"
        | "tee-object" => Effect::Changes(parameters.first_path().into_iter().map(write).collect()),
        "copy-item" => Effect::Changes(vec![write(parameters.destination())]),
        "move-item" | "rename-item" => {
            let moved = parameters.first_path().into_iter();
            let mut changes: Vec<_> = moved.map(|arg| (arg, Change::Move)).collect();
            if name == "move-item" {
                changes.push(write(parameters.destination()));
            }
            Effect::Changes(changes)
        }
        "invoke-webrequest" | "invoke-restmethod" => match parameters.named(&["outfile"]) {
            Some(file) => Effect::Changes(vec![write(file)]),
            None => Effect::Reads,
        },
        _ if READS.contains(&name) || VERBS.iter().any(|verb| name.starts_with(verb)) => {
            Effect::Reads
        }
        _ => return None,
    })
}

struct Parameters {
    named: Vec<(String, Arg)>,
    free: Vec<Arg>,
}

impl Parameters {
    fn of(args: &[Arg]) -> Self {
        const SWITCHES: [&str; 11] = [
            "recurse",
            "r",
            "force",
            "f",
            "fo",
            "append",
            "passthru",
            "nonewline",
            "whatif",
            "confirm",
            "verbose",
        ];
        let (mut named, mut free) = (Vec::new(), Vec::new());
        let mut current: Option<String> = None;
        for arg in args {
            if let Some(name) = arg.text.strip_prefix('-') {
                let name = name.to_lowercase();
                // `-Recurse:$true`.
                current =
                    (!name.contains(':') && !SWITCHES.contains(&name.as_str())).then_some(name);
                continue;
            }
            // An option of `cmd`, such as `/q`.
            if arg.text.len() == 2 && arg.text.starts_with('/') {
                continue;
            }
            match &current {
                // Lists have more than one value.
                Some(name) if is_path(name) => named.push((name.clone(), arg.clone())),
                Some(_) => current = None,
                None => free.push(arg.clone()),
            }
        }
        Self { named, free }
    }

    fn named(&self, names: &[&str]) -> Option<Arg> {
        let mut found = self
            .named
            .iter()
            .filter(|(name, _)| names.contains(&name.as_str()));
        found.next().map(|(_, arg)| arg.clone())
    }

    fn paths(&self) -> Vec<Arg> {
        let named = self
            .named
            .iter()
            .filter(|(name, _)| !DESTINATION.contains(&name.as_str()));
        let named = named.map(|(_, arg)| arg.clone());
        named.chain(self.free.iter().cloned()).collect()
    }

    fn first_path(&self) -> Option<Arg> {
        self.paths().into_iter().next()
    }

    /// The current folder, when it is not said.
    fn destination(&self) -> Arg {
        self.named(&DESTINATION)
            // Lists lose their commas, so in `-Path a b` the second looks like another source.
            .or_else(|| self.paths().into_iter().skip(1).last())
            .unwrap_or_else(|| Arg {
                text: ".".into(),
                cut: false,
            })
    }
}

const DESTINATION: [&str; 2] = ["destination", "dest"];

fn is_path(name: &str) -> bool {
    matches!(
        name,
        "path" | "literalpath" | "lp" | "filepath" | "outfile" | "name" | "destination" | "dest"
    )
}
