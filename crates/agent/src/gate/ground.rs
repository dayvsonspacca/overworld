//! The folders of a thread, and what changing something in each of them means.

use super::place::{Machine, Place, System};
use super::{Decision, Scope};

pub(super) struct Ground<'a> {
    pub(super) machine: &'a Machine,
    main: Place,
    worktree: Option<Place>,
    skills: Option<Place>,
    /// Where the agent may leave drafts.
    drafts: Vec<Place>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Zone {
    Worktree,
    Main,
    /// Inside `.git` of the project.
    GitInternals,
    Skills,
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
    pub(super) fn new(machine: &'a Machine, scope: &Scope, drafts: &[String]) -> Self {
        let place = |path: &str| machine.place(path, &machine.root());
        let drafts = machine.temp.iter().chain(drafts);
        Self {
            machine,
            main: place(&scope.main_dir.to_string_lossy()),
            worktree: scope.worktree.as_ref().map(|path| place(&path.to_string_lossy())),
            skills: scope.skills.as_ref().map(|path| place(&path.to_string_lossy())),
            drafts: drafts.map(|path| place(path)).collect(),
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
        let draft = |folder: &Place| self.machine.inside(place, folder).is_some();
        if self.skills.as_ref().is_some_and(draft) {
            Zone::Skills
        } else if self.drafts.iter().any(draft) {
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
            Change::Write => "change",
            Change::Move => "move",
            Change::Remove => "delete",
        };
        match self.zone(place) {
            Zone::Worktree | Zone::Drafts => Decision::Allow,
            Zone::Main if self.worktree.is_none() => Decision::NeedsWorktree,
            Zone::Main => self.main_is_protected(place),
            Zone::GitInternals => {
                Decision::Ask(format!("The agent is about to {verb} {shown}, which belongs to Git itself."))
            }
            Zone::Skills | Zone::Outside => {
                Decision::Ask(format!("The agent is about to {verb} {shown}, outside the project."))
            }
        }
    }

    /// Runs something that may change anything in `folder`.
    pub(super) fn run(&self, command: &str, folder: &Place) -> Decision {
        let shown = self.machine.show(folder);
        match self.zone(folder) {
            Zone::Worktree | Zone::Drafts => Decision::Allow,
            // A thread without a worktree gets one first, as with any other script.
            Zone::Skills if self.worktree.is_none() => Decision::NeedsWorktree,
            Zone::Skills => Decision::Allow,
            Zone::Main | Zone::GitInternals => match &self.worktree {
                None => Decision::NeedsWorktree,
                Some(worktree) => Decision::Deny(format!(
                    "`{command}` can change the project's main folder, which the IDE protects. Run it in the worktree of this conversation: {}",
                    self.machine.show(worktree)
                )),
            },
            Zone::Outside => Decision::Ask(format!(
                "The agent is about to run `{command}` in {shown}, outside the project."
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
        const WHY: &str = "This is the project's main folder, which the IDE protects.";
        let equivalent = self
            .machine
            .inside(place, &self.main)
            .zip(self.worktree.as_ref())
            .map(|(rest, worktree)| self.machine.show(&worktree.join(&rest)));
        Decision::Deny(match equivalent {
            Some(path) => {
                format!("{WHY} Make the change in the worktree of this conversation: {path}")
            }
            None => format!("{WHY} Work only in the worktree of this conversation."),
        })
    }
}

pub(super) fn worktree_is_ours(ground: &Ground<'_>) -> Decision {
    const WHY: &str = "The IDE creates and removes worktrees by itself, and the agent does not.";
    Decision::Deny(match &ground.worktree {
        Some(worktree) => format!(
            "{WHY} This conversation already has one: work in {}",
            ground.machine.show(worktree)
        ),
        None => format!(
            "{WHY} Change the project's files as usual: on the first change, the IDE prepares a worktree for this conversation."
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
