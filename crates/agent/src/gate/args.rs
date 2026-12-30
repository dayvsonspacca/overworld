//! Tells the options of a program from the rest.

use super::command::Arg;

/// The arguments of a program.
pub(super) struct Args<'a> {
    pub(super) all: &'a [Arg],
    /// Letters of the options without a value, which may share a word with others.
    pub(super) switches: &'static str,
}

impl<'a> Args<'a> {
    pub(super) fn of(all: &'a [Arg]) -> Self {
        Self { all, switches: "" }
    }

    pub(super) fn has(&self, options: &[&str]) -> bool {
        self.before_dashes().iter().any(|arg| {
            options.iter().any(|option| {
                let rest = self.after(option, &arg.text);
                let short = !option.starts_with("--") && !self.switches.is_empty();
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('=') || short)
            })
        })
    }

    /// The value of the first option found, as in `-o a`, `-oa`, `--output a` or `--output=a`.
    pub(super) fn option(&self, options: &[&str]) -> Option<Arg> {
        let args = self.before_dashes();
        args.iter().enumerate().find_map(|(at, arg)| {
            options.iter().find_map(|option| {
                let rest = self.after(option, &arg.text)?;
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

    /// What follows `option` in the word, if it is there.
    fn after<'t>(&self, option: &str, text: &'t str) -> Option<&'t str> {
        if let Some(rest) = text.strip_prefix(option) {
            return Some(rest);
        }
        let letter = option.strip_prefix('-').filter(|name| name.len() == 1)?;
        let group = text
            .strip_prefix('-')?
            .trim_start_matches(|next| self.switches.contains(next) && !letter.starts_with(next));
        group.strip_prefix(letter)
    }

    /// What is not an option nor the value of one of `valued`.
    pub(super) fn free(&self, valued: &[&str]) -> Vec<Arg> {
        let mut free = Vec::new();
        let mut args = self.all.iter();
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
        let end = self.all.iter().position(|arg| arg.text == "--");
        &self.all[..end.unwrap_or(self.all.len())]
    }
}
