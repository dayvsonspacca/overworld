//! Programs whose arguments say what they write.

use crate::gate::Decision;
use crate::gate::args::Args;
use crate::gate::command::{Arg, Effect};
use crate::gate::ground::Change;

/// `None` for the programs that are not here.
pub(super) fn effect(name: &str, args: &Args<'_>) -> Option<Effect> {
    let args = &Args {
        all: args.all,
        switches: switches(name),
    };
    let writes = |args: Vec<Arg>| changes(args, Change::Write);
    Some(match name {
        "rm" | "rmdir" | "unlink" => changes(args.free(&[]), Change::Remove),
        "shred" => changes(args.free(&["-n", "-s"]), Change::Remove),
        "mkdir" | "tee" => writes(args.free(&["-m"])),
        "touch" => writes(args.free(&["-d", "-r", "-t"])),
        "truncate" => writes(args.free(&["-s", "-r"])),
        "gzip" | "gunzip" | "bzip2" | "bunzip2" | "xz" | "unxz" | "zstd" => {
            // To the output, or only looking.
            if args.has(&["-c", "-l", "-t", "--stdout", "--list", "--test"]) {
                Effect::Reads
            } else {
                writes(args.free(&["-S"]))
            }
        }
        "chmod" | "chown" | "chgrp" => {
            // As in `chmod -x a`, where the mode looks like an option.
            let mode_is_option = args.all.iter().any(|arg| {
                arg.text
                    .strip_prefix('-')
                    .is_some_and(|mode| mode.starts_with(['r', 'w', 'x', 'X', 's', 't']))
            });
            let mut files = args.free(&[]);
            if !mode_is_option && !args.has(&["--reference"]) && !files.is_empty() {
                files.remove(0);
            }
            writes(files)
        }
        "mv" => match args.last(&["-t", "--target-directory"]) {
            Some(target) => {
                let mut sources = args.free(&["-t", "--target-directory", "-S"]);
                if args.option(&["-t", "--target-directory"]).is_none() {
                    sources.pop();
                }
                let mut all: Vec<_> = sources.into_iter().map(|arg| (arg, Change::Move)).collect();
                all.push((target, Change::Write));
                Effect::Changes(all)
            }
            None => Effect::Reads,
        },
        "cp" | "ln" | "install" | "rsync" | "scp" => {
            let target = match name {
                "rsync" => args.free(&["-e", "-f", "-T"]).into_iter().skip(1).last(),
                "scp" => {
                    let valued = ["-P", "-i", "-o", "-F", "-l", "-c", "-J", "-S"];
                    args.free(&valued).into_iter().skip(1).last()
                }
                _ => args.last(&["-t", "--target-directory"]),
            };
            if matches!(name, "rsync" | "scp")
                && let Some(remote) = target.as_ref().filter(|target| is_remote(&target.text))
            {
                return Some(Effect::Known(Decision::Ask(format!(
                    "The agent is about to send files to {}.",
                    remote.text
                ))));
            }
            let target = target.or_else(|| (name == "ln").then(here));
            writes(target.into_iter().collect())
        }
        "dd" => {
            let output = args.all.iter().find_map(|arg| {
                let text = arg.text.strip_prefix("of=")?;
                Some(Arg {
                    text: text.into(),
                    cut: arg.cut,
                })
            });
            output.map_or(Effect::Reads, |output| writes(vec![output]))
        }
        "sort" => optional(args.option(&["-o", "--output"])),
        "tree" => optional(args.option(&["-o"])),
        "curl" if args.has(&["-O", "-J", "--remote-name", "--remote-name-all"]) => {
            writes(vec![args.option(&["--output-dir"]).unwrap_or_else(here)])
        }
        "curl" => {
            let sends = [
                "-T",
                "-X",
                "-d",
                "-F",
                "--upload-file",
                "--request",
                "--data",
                "--data-raw",
                "--data-binary",
                "--form",
                "--json",
            ];
            match args.option(&["-o", "--output"]) {
                None if args.has(&sends) => return None,
                output => optional(output),
            }
        }
        "wget" => match args.option(&["-O", "--output-document", "-P", "--directory-prefix"]) {
            Some(output) if output.text == "-" => Effect::Reads,
            output => writes(vec![output.unwrap_or_else(here)]),
        },
        "sed" | "perl" if edits_in_place(name, args) => {
            let script = [
                "-e",
                "-f",
                "--expression",
                "--file",
                "-pe",
                "-pie",
                "-ne",
                "-i",
            ];
            let has_script = args.all.iter().any(|arg| {
                arg.text.starts_with("--expression")
                    || arg.text.starts_with("--file")
                    || (arg.text.starts_with('-') && arg.text.ends_with(['e', 'f']))
            });
            let mut files = args.free(&script[..if name == "sed" { 4 } else { 7 }]);
            if !has_script && !files.is_empty() {
                files.remove(0);
            }
            writes(files)
        }
        "sed" => Effect::Reads,
        "awk" | "gawk" | "mawk" if !awk_writes(args) => Effect::Reads,
        "yq" if !args.has(&["-i", "--inplace", "-yi"]) => Effect::Reads,
        "fd" | "fdfind" if !args.has(&["-x", "-X", "--exec", "--exec-batch"]) => Effect::Reads,
        "tar" => {
            // The first word needs no dash.
            let flags = |at: usize, text: &str| {
                at == 0 || (text.starts_with('-') && !text.starts_with("--"))
            };
            let position = |letter: char| {
                let mut args = args.all.iter().enumerate();
                args.position(|(at, arg)| {
                    flags(at, &arg.text) && !arg.text.starts_with("--") && arg.text.contains(letter)
                })
            };
            let short = |letter| position(letter).is_some();
            if short('t') || args.has(&["--list"]) {
                Effect::Reads
            } else if short('x') || args.has(&["--extract", "--get"]) {
                writes(vec![
                    args.option(&["-C", "--directory"]).unwrap_or_else(here),
                ])
            } else {
                let archive = position('f').and_then(|at| args.all.get(at + 1).cloned());
                optional(archive.or_else(|| args.option(&["--file"])))
            }
        }
        "unzip" if args.has(&["-l", "-t", "-v", "-p"]) => Effect::Reads,
        "unzip" => writes(vec![args.option(&["-d"]).unwrap_or_else(here)]),
        _ => return None,
    })
}

/// The options without a value that may come in the same word as another, as in `curl -sSLo a`.
fn switches(name: &str) -> &'static str {
    match name {
        "curl" => "sSfLkgivINOJR#0",
        "wget" => "qcNvrkpS",
        "cp" | "mv" | "ln" | "install" => "abdfilnprsuvxHLPRTDCZ",
        "sort" => "bdfgiMhnRrVcCmsuz",
        "unzip" => "oqjnuaCLX",
        "gzip" | "gunzip" | "bzip2" | "bunzip2" | "xz" | "unxz" | "zstd" => "dfkqrvnNz0123456789",
        _ => "",
    }
}

fn changes(args: Vec<Arg>, change: Change) -> Effect {
    Effect::Changes(args.into_iter().map(|arg| (arg, change)).collect())
}

fn optional(output: Option<Arg>) -> Effect {
    output.map_or(Effect::Reads, |output| changes(vec![output], Change::Write))
}

fn here() -> Arg {
    Arg {
        text: ".".into(),
        cut: false,
    }
}

/// `server:folder`, but not `C:\folder`.
fn is_remote(text: &str) -> bool {
    text.split_once(':')
        .is_some_and(|(server, _)| server.len() > 1 && !server.contains('/'))
}

fn edits_in_place(name: &str, args: &Args<'_>) -> bool {
    args.all.iter().any(|arg| {
        let Some(option) = arg.text.strip_prefix('-') else {
            return false;
        };
        if let Some(long) = option.strip_prefix('-') {
            return long.starts_with("in-place");
        }
        // The letters before `i` cannot take a value, such as the script of `-e`.
        let flags = if name == "sed" { "nErsuz" } else { "lnpwaW0" };
        option
            .trim_start_matches(|letter| flags.contains(letter))
            .starts_with('i')
    })
}

/// `print > "file"`, but not `$1 > 5`.
fn awk_writes(args: &Args<'_>) -> bool {
    args.all.iter().any(|arg| {
        let text = &arg.text;
        let to_file = text.split('>').skip(1).any(|after| {
            let after = after.trim_start();
            after.starts_with('"') || after.starts_with('$')
        });
        (text.contains("print") && to_file)
            || text.contains("system(")
            || text.contains("| \"")
            || text == "inplace"
    })
}
