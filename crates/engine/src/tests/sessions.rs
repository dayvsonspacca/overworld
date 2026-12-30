use super::fake::Did;
use super::world::World;

#[test]
fn the_session_idle_for_longer_makes_room() {
    let world = World::new();
    let mut ide = world.ide();
    let threads: Vec<_> = (0..6).map(|number| ide.run_new(&format!("say {number}"))).collect();
    assert_eq!(world.claude.open_sessions().len(), 6);
    let sessions: Vec<_> = world.claude.did().into_iter().filter_map(|did| match did {
        Did::New { session, .. } => Some(session),
        _ => None,
    }).collect();

    // The second becomes the oldest.
    ide.run(threads[0], "say Again");
    ide.run_new("say 6");
    let open = world.claude.open_sessions();
    assert_eq!(open.len(), 6);
    assert!(open.contains(&sessions[0]) && !open.contains(&sessions[1]));

    ide.run(threads[1], "say Back");
    assert!(ide.shows(threads[1], "agent: Back") && !ide.shows(threads[1], "could not reopen"));
    let open = world.claude.open_sessions();
    assert!(open.len() == 6 && open.contains(&sessions[1]) && !open.contains(&sessions[2]));
    ide.open_thread(threads[1]);
}

#[test]
fn a_working_session_is_never_closed() {
    let world = World::new();
    world.claude.hold("all");
    let mut ide = world.ide();
    let threads: Vec<_> = (0..8).map(|_| ide.new_thread("say Here\npause all\nsay Done")).collect();
    for thread in &threads {
        ide.wait_text(*thread, "agent: Here");
    }
    world.claude.release("all");
    for thread in &threads {
        ide.finish(*thread);
        assert!(ide.shows(*thread, "Done"));
    }
    assert_eq!(world.claude.count(|did| matches!(did, Did::Close { .. })), 0);
    ide.run(threads[0], "say More");
    ide.run_new("say One more");
    assert!(world.claude.open_sessions().len() <= 6);
}
