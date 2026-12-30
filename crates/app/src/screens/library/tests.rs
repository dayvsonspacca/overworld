use overworld_core::model::ThreadState;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

use super::remove::Next;
use super::*;
use crate::demo;
use crate::theme::theme;

fn show() -> State {
    let mut s = demo::state();
    open(&mut s, &mut Tx::default());
    s
}

fn draft(s: &mut State) -> &mut Draft {
    s.library.draft.as_mut().expect("a skill on screen")
}

fn window(s: State) -> Runtime<State> {
    let view = |s: &State, cx: &mut rune::Cx<State>| {
        let mut layer = Vec::new();
        let body = shell::view(s, theme(true), cx, &mut layer);
        rune_kit::root(body, layer)
    };
    let mut rt = Runtime::new(s, view, (1280.0, 800.0), Env::new(true, 1.0));
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<State>) {
    for _ in 0..3 {
        rt.frame(0.5);
    }
}

#[test]
fn a_new_skill_is_saved_and_stays_on_screen() {
    let mut s = show();
    let before = s.library.skills.len();
    leave(&mut s, Next::New);
    assert!(!s.library.is_changed());
    draft(&mut s).name = TextEdit::new("Bad Name");
    editor::save(&mut s);
    assert!(!draft(&mut s).saving, "the name is not valid");
    draft(&mut s).name = TextEdit::new("new-one");
    draft(&mut s).description = TextEdit::new("Use for new things");
    editor::save(&mut s);
    assert!(draft(&mut s).saving);
    s.pump();
    assert_eq!(s.library.skills.len(), before + 1);
    let shown = draft(&mut s);
    assert_eq!((shown.version, shown.name.text.as_str(), shown.saving), (Some(1), "new-one", false));
    assert!(!s.library.is_changed());
}

#[test]
fn what_was_written_is_only_lost_when_the_user_says_so() {
    let mut s = show();
    let other = s.library.skills[1].id;
    draft(&mut s).body.insert("More. ");
    leave(&mut s, Next::Show(other));
    assert!(s.library.asking.is_some() && draft(&mut s).id != other);

    // Going elsewhere and back keeps it, and so does a change that is not of this skill.
    close(&mut s);
    s.pump();
    let skills = s.library.skills.clone();
    s.apply(Event::Skills(skills));
    open(&mut s, &mut Tx::default());
    assert!(s.library.is_changed());

    s.library.asking = Some(remove::Asking::Discard(Next::Show(other)));
    remove::confirm(&mut s);
    assert_eq!(draft(&mut s).id, other);
    assert!(!s.library.is_changed());
}

#[test]
fn a_refusal_keeps_what_was_written() {
    let mut s = show();
    draft(&mut s).body.insert("More. ");
    let command = Command::SaveSkill(draft(&mut s).command());
    for on_screen in [true, false] {
        draft(&mut s).saving = true;
        if !on_screen {
            close(&mut s);
        }
        s.apply(Event::Error { command: Some(command.clone()), message: "The disk is full.".into() });
        assert!(!draft(&mut s).saving && s.library.is_changed());
        assert_eq!(s.library.problem.is_some(), on_screen);
        assert_eq!(s.error.is_some(), !on_screen);
        s.library.problem = None;
    }
}

#[test]
fn an_old_version_comes_back() {
    let mut s = show();
    let id = draft(&mut s).id;
    let old = draft(&mut s).body.text.clone();
    draft(&mut s).body = TextEdit::new("Changed");
    editor::save(&mut s);
    s.pump();
    history::open(&mut s, id);
    s.pump();
    let last = draft(&mut s).version.expect("saved");
    leave(&mut s, Next::Restore(id, last - 1));
    s.pump();
    assert_eq!((draft(&mut s).version, &draft(&mut s).body.text), (Some(last + 1), &old));
}

#[test]
fn deleting_shows_the_next_one() {
    let mut s = show();
    let id = draft(&mut s).id;
    s.library.asking = Some(remove::Asking::Delete(id));
    remove::confirm(&mut s);
    s.pump();
    assert!(s.library.saved(id).is_none());
    let next = s.library.skills[0].id;
    assert_eq!(draft(&mut s).id, next);
    for skill in s.library.skills.clone() {
        s.send(Command::DeleteSkill { skill: skill.id });
    }
    s.pump();
    assert!(s.library.draft.is_none());
}

#[test]
fn escape_goes_back_and_settings_do_not_trap() {
    let mut s = demo::state();
    let thread = s.threads.iter().find(|x| x.state == ThreadState::Idle).map(|x| x.id).expect("a thread");
    s.open_thread(thread);
    s.pump();
    open(&mut s, &mut Tx::default());
    let mut rt = window(s);
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    settle(&mut rt);
    assert_eq!(rt.state.route, Route::Thread(thread));

    let mut s = rt.state;
    super::super::settings::open(&mut s, &mut Tx::default());
    open(&mut s, &mut Tx::default());
    close(&mut s);
    assert_eq!(s.route, Route::Home);
}
