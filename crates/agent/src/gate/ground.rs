//! The folders of a thread, and what changing something in each of them means.

use super::place::{Machine, Place, System};
use super::{Decision, Scope};

pub(super) struct Ground<'a> {
    pub(super) machine: &'a Machine,
    main: Place,
    worktree: Option<Place>,
    /// Where the agent may leave drafts.
    drafts: Vec<Place>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Zone {
    Worktree,
    Main,
    /// Inside `.git` of the project.
    GitInternals,
    Drafts,
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Write,
    Move,
    Remove,
}

impl<'a> Ground<'a> {
    pub(super) fn new(machine: &'a Machine, scope: &Scope, scratchpad: Option<&str>) -> Self {
        let place = |path: &str| machine.place(path, &machine.root());
        let mut drafts: Vec<_> = machine.temp.iter().map(|path| place(path)).collect();
        drafts.extend(scratchpad.map(place));
        // Where Claude Code itself tells the agent to write its plans.
        drafts.push(place("~/.claude/plans"));
        Self {
            machine,
            main: place(&scope.main_dir.to_string_lossy()),
            worktree: scope
                .worktree
                .as_ref()
                .map(|path| place(&path.to_string_lossy())),
            drafts,
        }
    }

    /// Where the thread works.
    pub(super) fn base(&self) -> &Place {
        self.worktree.as_ref().unwrap_or(&self.main)
    }

    pub(super) fn has_worktree(&self) -> bool {
        self.worktree.is_some()
    }

    pub(super) fn zone(&self, place: &Place) -> Zone {
        // The worktree first, because it may be inside the main folder.
        let project = [
            (self.worktree.as_ref(), Zone::Worktree),
            (Some(&self.main), Zone::Main),
        ];
        for (folder, zone) in project {
            let Some(rest) = folder.and_then(|folder| self.machine.inside(place, folder)) else {
                continue;
            };
            let internal = rest.split('/').any(|part| self.machine.same(part, ".git"));
            return if internal { Zone::GitInternals } else { zone };
        }
        let draft = |folder| self.machine.inside(place, folder).is_some();
        if self.drafts.iter().any(draft) {
            Zone::Drafts
        } else {
            Zone::Outside
        }
    }

    /// Changes one file or folder.
    pub(super) fn change(&self, place: &Place, change: Change) -> Decision {
        let shown = self.machine.show(place);
        if change != Change::Write && self.holds_project(place) {
            return match &self.worktree {
                Some(worktree) if self.machine.inside(worktree, place).is_some() => {
                    worktree_is_ours(self)
                }
                Some(_) => self.main_is_protected(place),
                None => Decision::NeedsWorktree,
            };
        }
        let verb = match change {
            Change::Write => "alterar",
            Change::Move => "mover",
            Change::Remove => "apagar",
        };
        match self.zone(place) {
            Zone::Worktree | Zone::Drafts => Decision::Allow,
            Zone::Main if self.worktree.is_none() => Decision::NeedsWorktree,
            Zone::Main => self.main_is_protected(place),
            Zone::GitInternals => Decision::Ask(format!(
                "O agente vai {verb} {shown}, um arquivo interno do Git."
            )),
            Zone::Outside => {
                Decision::Ask(format!("O agente vai {verb} {shown}, fora do projeto."))
            }
        }
    }

    /// Runs something that may change anything in `folder`.
    pub(super) fn run(&self, command: &str, folder: &Place) -> Decision {
        let shown = self.machine.show(folder);
        match self.zone(folder) {
            Zone::Worktree | Zone::Drafts => Decision::Allow,
            Zone::Main | Zone::GitInternals => match &self.worktree {
                None => Decision::NeedsWorktree,
                Some(worktree) => Decision::Deny(format!(
                    "`{command}` pode alterar a pasta principal do projeto, que a IDE protege. \
                     Rode na worktree desta conversa: {}",
                    self.machine.show(worktree)
                )),
            },
            Zone::Outside => Decision::Ask(format!(
                "O agente vai rodar `{command}` em {shown}, fora do projeto."
            )),
        }
    }

    /// Whether removing `place` would take the worktree or the main folder with it.
    fn holds_project(&self, place: &Place) -> bool {
        let folders = [self.worktree.as_ref(), Some(&self.main)];
        folders
            .into_iter()
            .flatten()
            .any(|folder| self.machine.inside(folder, place).is_some())
    }

    fn main_is_protected(&self, place: &Place) -> Decision {
        const WHY: &str = "Esta é a pasta principal do projeto, que a IDE protege.";
        let equivalent = self
            .machine
            .inside(place, &self.main)
            .zip(self.worktree.as_ref())
            .map(|(rest, worktree)| self.machine.show(&worktree.join(&rest)));
        Decision::Deny(match equivalent {
            Some(path) => format!("{WHY} Faça a mudança na worktree desta conversa: {path}"),
            None => format!("{WHY} Trabalhe só na worktree desta conversa."),
        })
    }
}

pub(super) fn worktree_is_ours(ground: &Ground<'_>) -> Decision {
    const WHY: &str = "A IDE cria e remove as worktrees sozinha, e o agente não faz isso.";
    Decision::Deny(match &ground.worktree {
        Some(worktree) => format!(
            "{WHY} Esta conversa já tem a dela: trabalhe em {}",
            ground.machine.show(worktree)
        ),
        None => format!(
            "{WHY} Altere os arquivos do projeto normalmente: na primeira mudança, a IDE prepara \
             uma worktree para esta conversa."
        ),
    })
}

/// The name of a program without folder nor extension, as it is compared in the rules.
pub(super) fn program(path: &str, machine: &Machine) -> String {
    let name = path.rsplit(machine.separators()).next().unwrap_or(path);
    match machine.system {
        System::Unix => name.into(),
        System::Windows => {
            let name = name.to_lowercase();
            let short = [".exe", ".cmd", ".bat"]
                .iter()
                .find_map(|extension| name.strip_suffix(extension));
            short.map_or(name.clone(), str::to_owned)
        }
    }
}
