//! Tells the options of a program from the rest.

use super::command::Arg;

/// The arguments of a program.
pub(super) struct Args<'a>(pub(super) &'a [Arg]);

impl Args<'_> {
    pub(super) fn has(&self, options: &[&str]) -> bool {
        self.before_dashes()
            .iter()
            .any(|arg| options.contains(&arg.text.split('=').next().unwrap_or_default()))
    }

    /// The value of the first option found, as in `-o a`, `-oa`, `--output a` or `--output=a`.
    pub(super) fn option(&self, options: &[&str]) -> Option<Arg> {
        let args = self.before_dashes();
        args.iter().enumerate().find_map(|(at, arg)| {
            options.iter().find_map(|option| {
                let rest = arg.text.strip_prefix(option)?;
                if rest.is_empty() {
                    return args.get(at + 1).cloned();
                }
                let value = match rest.strip_prefix('=') {
                    Some(value) => value,
                    None if option.starts_with("--") => return None,
                    None => rest,
                };
                Some(Arg {
                    text: value.into(),
                    cut: arg.cut,
                })
            })
        })
    }

    /// What is not an option nor the value of one of `valued`.
    pub(super) fn free(&self, valued: &[&str]) -> Vec<Arg> {
        let mut free = Vec::new();
        let mut args = self.0.iter();
        while let Some(arg) = args.next() {
            if arg.text == "--" {
                free.extend(args.cloned());
                break;
            } else if valued.contains(&arg.text.as_str()) {
                args.next();
            } else if !arg.text.starts_with('-') || arg.text == "-" {
                free.push(arg.clone());
            }
        }
        free
    }

    /// The target of `cp` and the like: the last one, unless an option says it.
    pub(super) fn last(&self, options: &[&str]) -> Option<Arg> {
        self.option(options)
            .or_else(|| self.free(options).into_iter().skip(1).last())
    }

    fn before_dashes(&self) -> &[Arg] {
        let end = self.0.iter().position(|arg| arg.text == "--");
        &self.0[..end.unwrap_or(self.0.len())]
    }
}
