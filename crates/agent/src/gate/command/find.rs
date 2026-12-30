//! `find`, which can also remove files and run commands.

use super::{Arg, Effect, Judge, State};
use crate::gate::Decision;
use crate::gate::ground::Change;

impl Judge<'_> {
    pub(super) fn find(&self, args: &[Arg], shown: &str, state: &mut State) -> Decision {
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
                                root.below()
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
