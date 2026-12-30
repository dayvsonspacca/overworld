use super::*;
use crate::demo;
use overworld_core::model::ThreadId;

fn write(s: &mut State, text: &str) {
    s.new_thread.draft = TextEdit::default();
    s.new_thread.draft.insert(text);
}

#[test]
fn opens_the_thread_it_created_and_clears_the_draft() {
    let mut s = demo::state();
    let project = s.projects[3].id;
    start(&mut s, Some(project));
    write(&mut s, "  Change the logo\n");
    create(&mut s, &mut Tx::default());
    assert!(!can_create(&s), "a second Enter must not create another");
    s.pump();
    let thread = s.current().unwrap();
    assert_eq!((thread.project, thread.title.as_str()), (project, "Change the logo"));
    assert!(s.new_thread.draft.text.is_empty());
}

#[test]
fn a_thread_that_arrives_after_the_user_left_does_not_pull_them_back() {
    let mut s = demo::state();
    let other = s.threads[4].id;
    write(&mut s, "Hi");
    create(&mut s, &mut Tx::default());
    s.open_thread(other);
    s.pump();
    assert_eq!(s.route, Route::Thread(other));
}

#[test]
fn other_threads_changing_do_not_count_as_the_created_one() {
    let mut s = demo::state();
    start(&mut s, None);
    let known = s.threads[0].clone();
    wait_for_thread(&mut s, known.project, None);
    s.apply(Event::ThreadChanged(known.clone()));
    let child = Thread { id: ThreadId::new(), parent: Some(known.id), ..known };
    s.apply(Event::ThreadChanged(child));
    assert_eq!(s.route, Route::NewThread);
}

#[test]
fn a_failure_keeps_the_text_and_shows_only_by_the_field() {
    let mut s = demo::state();
    write(&mut s, "Hi");
    let project = chosen(&s).unwrap().id;
    wait_for_thread(&mut s, project, Some("Hi".into()));
    s.apply(Event::Error { command: Some(Command::ListWorktrees), message: "not this".into() });
    assert!(!can_create(&s) && !shows(&s, "not this"), "still waiting");
    let command = Some(Command::NewThread { project, prompt: "Hi".into() });
    s.apply(Event::Error { command, message: "no disk".into() });
    assert!(shows(&s, "no disk"));
    assert!(can_create(&s));
    dismiss(&mut s);
    assert_eq!(s.error, None);
}

#[test]
fn the_project_used_last_comes_chosen() {
    let mut s = demo::state();
    let last = s.threads[0].project;
    start(&mut s, None);
    assert_eq!(chosen(&s).unwrap().id, last);
}

#[test]
fn the_project_does_not_change_when_another_thread_moves() {
    let mut s = demo::state();
    start(&mut s, None);
    let before = chosen(&s).unwrap().id;
    let mut other = s.threads.iter().find(|x| x.project != before).unwrap().clone();
    other.updated_at = s.now + 1;
    s.apply(Event::ThreadChanged(other));
    assert_ne!(s.threads[0].project, before);
    assert_eq!(chosen(&s).unwrap().id, before);
}

#[test]
fn continuing_a_branch_keeps_the_message_not_sent() {
    let mut s = demo::state();
    write(&mut s, "Hi");
    let project = chosen(&s).unwrap().id;
    wait_for_thread(&mut s, project, None);
    s.send(Command::ContinueBranch { project, branch: "feature/coupon".into() });
    s.pump();
    assert_eq!(s.current().unwrap().title, "feature/coupon");
    assert_eq!(s.new_thread.draft.text, "Hi");
}

#[test]
fn a_known_folder_picks_the_innermost_project() {
    let mut s = demo::state();
    let mut inner = s.projects[0].clone();
    inner.id = ProjectId::new();
    inner.path = s.projects[0].path.join("site");
    s.projects.push(inner.clone());
    s.new_thread.add = AddProject::Checking { path: inner.path.clone(), pick: true };
    s.apply(Event::Projects(s.projects.clone()));
    assert_eq!(chosen(&s).unwrap().id, inner.id);
}

#[test]
fn an_added_project_comes_chosen() {
    let mut s = demo::state();
    add_folder(&mut s, "/home/ana/Projects/fresh".into(), true);
    s.pump();
    assert_eq!(chosen(&s).unwrap().name, "fresh");
    assert_eq!(adding(&s), None);
}

#[test]
fn a_refused_folder_says_why() {
    let mut s = demo::state();
    add_folder(&mut s, "/home/ana/Downloads".into(), true);
    s.pump();
    assert!(matches!(&s.new_thread.add, AddProject::Failed(e) if e.starts_with("Downloads is not")));
    assert_eq!(s.projects.len(), 4);
}

#[test]
fn a_project_without_remote_is_not_asked_for_branches() {
    let mut s = demo::state();
    let local = s.projects.iter().find(|p| p.remote.is_none()).unwrap().id;
    start(&mut s, Some(local));
    branches::load(&mut s);
    assert!(!s.pump());
}

#[test]
fn a_project_removed_does_not_stay_chosen() {
    let mut s = demo::state();
    let gone = s.projects.iter().find(|p| p.name == "dotfiles").unwrap().clone();
    start(&mut s, Some(gone.id));
    write(&mut s, "Hi");
    s.send(Command::RemoveProject { project: gone.id });
    s.pump();
    assert_eq!(s.new_thread.project, Some(s.threads[0].project), "the one used last");
    add_folder(&mut s, "/home/ana/Downloads".into(), true);
    s.pump();
    assert_ne!(chosen(&s).unwrap().id, gone.id);
    assert_eq!(s.new_thread.draft.text, "Hi");
}

#[test]
fn a_removal_does_not_answer_for_the_folder_being_added() {
    let mut s = demo::state();
    let gone = s.projects.iter().find(|p| p.name == "dotfiles").unwrap().id;
    wait_for_project(&mut s, "/home/ana/Projects/fresh".into(), true);
    s.send(Command::RemoveProject { project: gone });
    s.pump();
    assert!(adding(&s).is_some());
}

#[test]
fn a_project_added_in_the_settings_does_not_take_the_message() {
    let mut s = demo::state();
    start(&mut s, None);
    write(&mut s, "Hi");
    let before = chosen(&s).unwrap().id;
    settings::open(&mut s, &mut Tx::default());
    add_folder(&mut s, "/home/ana/Projects/fresh".into(), false);
    settings::close(&mut s);
    s.pump();
    assert_eq!((s.projects.len(), adding(&s)), (5, None));
    assert_eq!(chosen(&s).unwrap().id, before);
}
