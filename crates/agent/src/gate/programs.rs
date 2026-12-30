//! What common programs do, by their arguments. Those that are not here may change anything in
//! the folder where they run.

use super::args::Args;
use super::command::{Arg, Effect, State};
use super::ground::Ground;
use super::powershell;

mod writers;

/// Never write, whatever the arguments.
const READERS: &[&str] = &[
    "ls",
    "cat",
    "head",
    "tail",
    "wc",
    "pwd",
    "echo",
    "printf",
    "which",
    "whereis",
    "type",
    "file",
    "stat",
    "du",
    "df",
    "less",
    "more",
    "bat",
    "rg",
    "grep",
    "egrep",
    "fgrep",
    "zgrep",
    "zcat",
    "ag",
    "ack",
    "cut",
    "tr",
    "uniq",
    "comm",
    "diff",
    "cmp",
    "nl",
    "tac",
    "rev",
    "paste",
    "column",
    "fold",
    "fmt",
    "expand",
    "basename",
    "dirname",
    "realpath",
    "readlink",
    "date",
    "cal",
    "whoami",
    "id",
    "groups",
    "uname",
    "hostname",
    "uptime",
    "free",
    "ps",
    "pgrep",
    "printenv",
    "locale",
    "test",
    "[",
    "[[",
    "true",
    "false",
    ":",
    "sleep",
    "seq",
    "jq",
    "xxd",
    "od",
    "hexdump",
    "strings",
    "md5sum",
    "sha1sum",
    "sha256sum",
    "sha512sum",
    "shasum",
    "cksum",
    "b2sum",
    "base64",
    "lscpu",
    "lsblk",
    "lsusb",
    "lspci",
    "lsof",
    "ss",
    "netstat",
    "nproc",
    "tput",
    "clear",
    "man",
    "help",
    "history",
    "jobs",
    "wait",
    "exit",
    "return",
    "break",
    "continue",
    "set",
    "shopt",
    "unset",
    "export",
    "local",
    "declare",
    "typeset",
    "readonly",
    "read",
    "shift",
    "alias",
    "umask",
    "ulimit",
    "trap",
    "eza",
    "exa",
    "getent",
    "dig",
    "host",
    "nslookup",
    "ping",
    "pidof",
    "tokei",
    "cloc",
    "scc",
    "journalctl",
    "for",
    "select",
    "let",
    "dir",
    "where",
    "findstr",
    "more.com",
];

/// Subcommands that only read.
const READING: &[(&str, &[&str])] = &[
    (
        "npm",
        &[
            "ls", "list", "view", "info", "outdated", "why", "root", "prefix", "ping",
        ],
    ),
    (
        "pnpm",
        &["ls", "list", "view", "info", "outdated", "why", "root"],
    ),
    ("yarn", &["list", "info", "outdated", "why"]),
    ("bun", &["pm"]),
    (
        "cargo",
        &["tree", "search", "--list", "pkgid", "locate-project"],
    ),
    ("rustup", &["show", "which"]),
    ("go", &["version", "env", "list", "doc"]),
    ("pip", &["list", "show", "freeze", "check"]),
    ("pip3", &["list", "show", "freeze", "check"]),
    (
        "docker",
        &[
            "ps", "images", "logs", "inspect", "version", "info", "stats", "top",
        ],
    ),
    (
        "podman",
        &[
            "ps", "images", "logs", "inspect", "version", "info", "stats", "top",
        ],
    ),
    ("kubectl", &["get", "describe", "logs", "version"]),
    (
        "systemctl",
        &["status", "is-active", "is-enabled", "list-units", "show"],
    ),
    ("composer", &["show", "outdated", "why"]),
    ("brew", &["list", "info", "search"]),
    ("gem", &["list"]),
];

/// Options that say in which folder a program works.
const FOLDERS: &[(&str, &[&str])] = &[
    ("npm", &["--prefix", "-C"]),
    ("pnpm", &["--dir", "-C", "--prefix"]),
    ("yarn", &["--cwd"]),
    ("bun", &["--cwd"]),
    ("make", &["-C", "--directory"]),
    ("gmake", &["-C", "--directory"]),
    ("ninja", &["-C"]),
    ("go", &["-C"]),
    ("cargo", &["--manifest-path", "-C", "--target-dir"]),
    ("uv", &["--directory", "--project"]),
    ("poetry", &["--directory", "-C"]),
    ("composer", &["--working-dir", "-d"]),
    ("patch", &["-d", "--directory"]),
    ("just", &["--working-directory", "-d"]),
];

/// Programs that run another one: options with a value, and how many words come before it.
const WRAPPERS: &[(&str, &[&str], usize)] = &[
    ("env", &["-u", "--unset", "-C", "--chdir"], 0),
    ("sudo", &["-u", "-g", "-p", "-h", "-C", "-D"], 0),
    ("doas", &["-u", "-C"], 0),
    ("nohup", &[], 0),
    ("setsid", &[], 0),
    ("command", &[], 0),
    ("builtin", &[], 0),
    ("exec", &["-a"], 0),
    ("time", &["-f", "-o"], 0),
    ("timeout", &["-k", "-s", "--kill-after", "--signal"], 1),
    ("nice", &["-n"], 0),
    ("ionice", &["-c", "-n"], 0),
    ("stdbuf", &["-i", "-o", "-e"], 0),
    ("flock", &["-w", "-E"], 1),
    (
        "xargs",
        &[
            "-n",
            "-I",
            "-P",
            "-d",
            "-L",
            "-s",
            "-a",
            "-E",
            "--max-args",
            "--max-procs",
        ],
        0,
    ),
];

/// The command inside `env X=1 cmd` or `timeout 5 cmd`. Empty when there is none.
pub(super) fn wrapped<'a>(name: &str, args: &'a [Arg]) -> Option<&'a [Arg]> {
    let (_, valued, before) = WRAPPERS.iter().find(|(wrapper, ..)| *wrapper == name)?;
    // `command -v cargo` only looks for it.
    if name == "command"
        && args
            .first()
            .is_some_and(|arg| matches!(&*arg.text, "-v" | "-V"))
    {
        return Some(&[]);
    }
    let mut before = *before;
    let mut at = 0;
    while let Some(arg) = args.get(at) {
        if arg.text == "--" {
            at += 1 + before;
            break;
        } else if arg.text.starts_with('-') {
            at += 1 + usize::from(valued.contains(&arg.text.as_str()));
        } else if name == "env" && arg.text.contains('=') {
            at += 1;
        } else if before > 0 {
            before -= 1;
            at += 1;
        } else {
            break;
        }
    }
    Some(args.get(at..).unwrap_or_default())
}

/// The command that `xargs` runs with what comes from the pipe.
pub(super) fn given(command: &[Arg], options: &[Arg], piped: &[Arg]) -> Vec<Arg> {
    let Some(mark) = Args::of(options).option(&["-I", "--replace"]) else {
        return command.iter().chain(piped).cloned().collect();
    };
    let given = command
        .iter()
        .flat_map(|arg| match arg.text.split_once(&mark.text) {
            Some(("", "")) if !piped.is_empty() => piped.to_vec(),
            Some((before, _)) => vec![Arg {
                text: before.into(),
                cut: true,
            }],
            None => vec![arg.clone()],
        });
    given.collect()
}

pub(super) fn only_asks_version(name: &str, args: &[Arg]) -> bool {
    const SHORT: [&str; 9] = [
        "node", "npm", "npx", "pnpm", "yarn", "bun", "php", "ruby", "deno",
    ];
    match args {
        [only] => {
            matches!(&*only.text, "--version" | "-V" | "--help")
                || (only.text == "-v" && SHORT.contains(&name))
                || (only.text == "-version" && name == "java")
        }
        _ => false,
    }
}

pub(super) fn effect(ground: &Ground<'_>, name: &str, args: &[Arg], state: &State) -> Effect {
    if let Some(effect) = powershell_effect(ground, name, args) {
        return effect;
    }
    let first = args.first().map_or("", |arg| &arg.text);
    let reads = READING
        .iter()
        .any(|(program, commands)| *program == name && commands.contains(&first));
    if READERS.contains(&name) || only_asks_version(name, args) || reads {
        return Effect::Reads;
    }
    let args = Args::of(args);
    writers::effect(name, &args).unwrap_or_else(|| {
        let folder = FOLDERS
            .iter()
            .find(|(program, _)| *program == name)
            .and_then(|(_, options)| args.option(options));
        let folder = folder.as_ref().and_then(Arg::path).map_or_else(
            || state.folder.clone(),
            |path| ground.machine.place(path, &state.folder),
        );
        Effect::RunsIn(folder)
    })
}

/// Its commands have names that nothing else uses, so they can be recognised anywhere.
fn powershell_effect(ground: &Ground<'_>, name: &str, args: &[Arg]) -> Option<Effect> {
    let named_by_it = name.contains('-') || ground.machine.system == super::place::System::Windows;
    named_by_it
        .then(|| powershell::effect(name, args))
        .flatten()
}
