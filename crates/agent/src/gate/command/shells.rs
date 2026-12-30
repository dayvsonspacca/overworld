//! Shells started by other commands.

use super::Arg;
use crate::gate::syntax::Dialect;

/// The script a shell receives in its arguments or input, and the language of it.
pub(super) fn inner_script(
    name: &str,
    args: &[Arg],
    input: Option<&str>,
) -> Option<(String, Dialect)> {
    match name {
        "cmd" => {
            let at = args
                .iter()
                .position(|arg| arg.text.trim_start_matches('/').eq_ignore_ascii_case("c"))?;
            Some((joined(&args[at + 1..])?, Dialect::PowerShell))
        }
        "powershell" | "pwsh" => {
            let at = args.iter().position(|arg| {
                let text = arg.text.to_lowercase();
                text == "-c" || (text.len() > 3 && "-command".starts_with(&text))
            })?;
            Some((joined(&args[at + 1..])?, Dialect::PowerShell))
        }
        _ => {
            let script = |arg: &Arg| {
                arg.text.starts_with('-') && !arg.text.starts_with("--") && arg.text.contains('c')
            };
            if let Some(at) = args.iter().position(script) {
                let text = args[at + 1..]
                    .iter()
                    .find(|arg| !arg.text.starts_with(['-', '+']))?;
                return (!text.cut).then(|| (text.text.clone(), Dialect::Posix));
            }
            // With a file, the input is for the script in it.
            let file = args.iter().any(|arg| !arg.text.starts_with('-'));
            let input = input.filter(|_| !file)?;
            Some((input.into(), Dialect::Posix))
        }
    }
}

pub(super) fn joined(args: &[Arg]) -> Option<String> {
    if args.iter().any(|arg| arg.cut) {
        return None;
    }
    let texts: Vec<_> = args.iter().map(|arg| arg.text.as_str()).collect();
    Some(texts.join(" "))
}
