use overworld_core::model::{Model, Project, Thread, ThreadState};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

use super::*;
use crate::demo;
use crate::state::Appearance;
use crate::theme::theme;

fn show(s: &mut State) {
    open(s, &mut Tx::default());
}

fn project(s: &State, name: &str) -> Project {
    s.projects.iter().find(|p| p.name == name).cloned().expect("a demo project")
}

fn remove(s: &mut State, project: &Project) {
    remove::ask(s, project.id);
    remove::confirm(s);
    s.pump();
}

/// The screen as the window shows it, for keys.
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

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    settle(rt);
}

#[test]
fn escape_returns_to_where_the_user_was() {
    let mut s = demo::state();
    let thread = s.threads[1].id;
    for place in [Route::Home, Route::NewThread, Route::Thread(thread)] {
        s.route = place;
        show(&mut s);
        show(&mut s);
        assert_eq!(s.route, Route::Settings);
        let mut rt = window(s);
        press(&mut rt, Key::Escape);
        assert_eq!(rt.state.route, place);
        s = rt.state;
    }
}

#[test]
fn escape_closes_what_is_on_top_first() {
    let mut s = demo::state();
    show(&mut s);
    s.settings.models_open = true;
    let mut rt = window(s);
    press(&mut rt, Key::Escape);
    assert!(!rt.state.settings.models_open);
    assert_eq!(rt.state.route, Route::Settings);

    let id = rt.state.projects[3].id;
    rt.update(|s, _| remove::ask(s, id));
    settle(&mut rt);
    press(&mut rt, Key::Escape);
    assert!(!rt.state.settings.removal.asks());
    assert_eq!(rt.state.route, Route::Settings);
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.route, Route::Home);
}

#[test]
fn a_refused_removal_is_said_by_the_project_and_nowhere_else() {
    let mut s = demo::state();
    let busy = project(&s, "web-shop");
    show(&mut s);
    remove(&mut s, &busy);
    assert_eq!(s.projects.len(), 4);
    assert!(s.settings.removal.problem(busy.id).is_some());
    assert!(!s.settings.removal.waits(busy.id));
    assert_eq!(s.error, None);

    // The user left before the answer: it is said where they are.
    close(&mut s);
    s.apply(Event::Error {
        command: Some(Command::RemoveProject { project: busy.id }),
        message: "Cart is working.".into(),
    });
    assert_eq!(s.error.as_deref(), Some("Cart is working."));
}

#[test]
fn removing_the_project_of_the_thread_behind_goes_back_to_home() {
    let mut s = demo::state();
    let gone = project(&s, "dotfiles");
    let thread = s.threads.iter().find(|x| x.project == gone.id).map(|x| x.id).expect("a thread");
    s.open_thread(thread);
    s.pump();
    show(&mut s);
    remove(&mut s, &gone);
    assert_eq!((s.route, s.projects.len()), (Route::Settings, 3));
    assert!(s.thread(thread).is_none());
    close(&mut s);
    assert_eq!(s.route, Route::Home);
}

#[test]
fn the_folder_added_again_brings_the_threads_back() {
    let mut s = demo::state();
    let before = s.threads.len();
    let gone = project(&s, "dotfiles");
    show(&mut s);
    remove(&mut s, &gone);
    assert!(s.threads.len() < before);
    new_thread::add_folder(&mut s, gone.path.clone(), false);
    s.pump();
    assert_eq!((s.threads.len(), s.projects.len()), (before, 4));
}

#[test]
fn without_projects_the_setup_takes_over_and_leads_to_home() {
    let mut s = demo::state();
    for x in s.threads.clone() {
        s.send(Command::Cancel { thread: x.id });
    }
    s.pump();
    show(&mut s);
    for p in s.projects.clone() {
        remove(&mut s, &p);
    }
    assert!(first_use::needed(&s));
    assert_eq!(s.route, Route::Home);
    show(&mut s);
    assert_eq!(s.route, Route::Home, "nothing opens behind the setup");
    new_thread::add_folder(&mut s, "/home/ana/Projects/fresh".into(), false);
    s.pump();
    assert_eq!((s.projects.len(), s.route), (1, Route::Home));
}

#[test]
fn a_thread_created_meanwhile_is_where_the_user_goes_back_to() {
    let mut s = demo::state();
    new_thread::start(&mut s, None);
    show(&mut s);
    let created = Thread { state: ThreadState::Working, ..s.threads[4].clone() };
    thread_created(&mut s, created.id);
    assert_eq!(s.route, Route::Settings);
    close(&mut s);
    assert_eq!(s.route, Route::Thread(created.id));
}

#[test]
fn a_failure_to_save_shows_until_the_next_answer() {
    let mut s = demo::state();
    show(&mut s);
    let settings = Settings { default_model: Some("haiku".into()) };
    let command = Some(Command::ChangeSettings(settings.clone()));
    s.apply(Event::Error { command, message: "The disk is full.".into() });
    assert!(s.settings.unsaved.is_some() && s.error.is_none());
    let models = vec![Model { id: "another".into(), name: "Another".into() }];
    s.apply(Event::Settings { settings: Settings::default(), models });
    assert!(s.settings.unsaved.is_some(), "only the models changed");
    s.send(Command::ChangeSettings(settings.clone()));
    s.pump();
    assert_eq!((&s.settings.unsaved, &s.settings.saved), (&None, &settings));
}

#[test]
fn every_control_is_reached_by_tab_and_the_theme_changes_with_the_arrows() {
    let mut s = demo::state();
    s.appearance = Appearance::Dark;
    let mut rt = window(s);
    rt.update(open);
    settle(&mut rt);
    let mut reached = Vec::new();
    for _ in 0..12 {
        reached.extend(rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.accessible_name));
        if reached.last().is_some_and(|label| label == "Dark") {
            press(&mut rt, Key::Right);
            assert_eq!(rt.state.appearance, Appearance::Light);
        }
        press(&mut rt, Key::Tab);
    }
    let expected =
        ["Back", "Dark", "Model of new threads: Let the agent choose", "Add project", "Remove web-shop", "Remove overworld"];
    assert_eq!(reached.get(..expected.len()), Some(expected.map(String::from).as_slice()));
}

#[test]
fn each_removal_has_its_own_answer() {
    let mut s = demo::state();
    show(&mut s);
    let (first, second) = (project(&s, "web-shop"), project(&s, "payments-api"));
    for p in [&first, &second] {
        remove::ask(&mut s, p.id);
        remove::confirm(&mut s);
    }
    assert!(s.settings.removal.waits(first.id) && s.settings.removal.waits(second.id));
    close(&mut s);
    show(&mut s);
    assert!(s.settings.removal.waits(first.id), "still on its way");
    s.pump();
    assert!(s.settings.removal.problem(first.id).is_some());
    remove::dismiss(&mut s, first.id);
    assert!(s.settings.removal.problem(second.id).is_some());
}

#[test]
fn a_failure_without_a_place_here_is_said_at_the_top() {
    let mut s = demo::state();
    show(&mut s);
    let gone = Command::RemoveProject { project: overworld_core::model::ProjectId::new() };
    s.apply(Event::Error { command: Some(gone), message: "It is not on the list.".into() });
    let rt = window(s);
    assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("It is not on the list.")));
}
