//! `gh` and `glab`.

use super::Decision;
use super::args::Args;
use super::command::{Arg, Effect, State};

pub(super) fn effect(program: &str, args: &[Arg], state: &State) -> Effect {
    const READS: [&str; 13] = [
        "view", "list", "ls", "status", "diff", "checks", "watch", "get", "show", "trace",
        "search", "verify", "logs",
    ];
    let args = Args::of(args);
    let free = args.free(&["-R", "--repo", "--hostname"]);
    let word = |at: usize| free.get(at).map_or("", |arg| arg.text.as_str());
    let (group, action) = (word(0), word(1));
    let site = if program == "gh" { "GitHub" } else { "GitLab" };
    let ask = |what: String| Effect::Known(Decision::Ask(format!("The agent is about to {what}.")));

    match (group, action) {
        _ if args.has(&["--help", "-h", "--version"]) => Effect::Reads,
        ("" | "search" | "status" | "help" | "version" | "browse" | "completion", _) => {
            Effect::Reads
        }
        ("pr" | "mr", "create" | "new") => ask(format!("open a PR on {site}")),
        ("pr" | "mr", "merge" | "accept") => ask(format!("merge a PR on {site}")),
        ("api", _) if !api_changes(&args) => Effect::Reads,
        ("pr" | "mr", "checkout" | "co") | ("repo", "clone") | (_, "download") => {
            Effect::RunsIn(state.folder.clone())
        }
        (_, action) if READS.contains(&action) => Effect::Reads,
        _ => ask(format!(
            "change something on {site} with `{}`",
            format!("{program} {group} {action}").trim_end()
        )),
    }
}

/// Fields make it a `POST`, unless the method says otherwise.
fn api_changes(args: &Args<'_>) -> bool {
    const FIELDS: [&str; 5] = ["-f", "-F", "--field", "--raw-field", "--input"];
    match args.option(&["-X", "--method"]) {
        Some(method) => !method.text.eq_ignore_ascii_case("get"),
        None => args.has(&FIELDS),
    }
}
