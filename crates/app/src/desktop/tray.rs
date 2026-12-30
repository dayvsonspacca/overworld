//! The icon in the system tray. It lights up while a thread waits for the user.

use overworld_core::model::ThreadState;
use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

use crate::format::count;
use crate::state::State;

const OPEN: &str = "open";
const QUIT: &str = "quit";
const SIZE: u32 = 32;

fn waiting(s: &State) -> usize {
    s.threads.iter().filter(|t| t.state == ThreadState::WaitingForUser).count()
}

/// Without a tray the app still works: opening it again brings the window back.
pub fn install(s: &mut State, app_id: &str) {
    if s.desktop.tray.is_some() {
        return;
    }
    let Some(handle) = s.desktop.handle.clone() else { return };
    let spec = TraySpec::new(app_id, "Overworld", icon(false)).tooltip(tooltip(0)).menu(vec![
        TrayItem::action(OPEN, "Open"),
        TrayItem::Separator,
        TrayItem::action(QUIT, "Quit"),
    ]);
    let tray = Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token: Some(token) } => handle.activate(token),
        TrayEvent::Activate { token: None } => handle.open(),
        TrayEvent::Menu(id) if id == OPEN => match Tray::take_activation_token() {
            Some(token) => handle.activate(token),
            None => handle.open(),
        },
        TrayEvent::Menu(id) if id == QUIT => handle.update(|s: &mut State, tx| {
            super::request_quit(s, tx);
            super::run(s, tx);
        }),
        _ => {}
    });
    s.desktop.tray = tray.ok();
    s.desktop.waiting_shown = 0;
    refresh(s);
}

pub fn refresh(s: &mut State) {
    let n = waiting(s);
    let Some(tray) = &s.desktop.tray else { return };
    if n == s.desktop.waiting_shown {
        return;
    }
    if (n == 0) != (s.desktop.waiting_shown == 0) {
        // The old icon stays if the tray refuses the new one.
        let _ = tray.set_icon(icon(n > 0));
    }
    tray.set_tooltip(tooltip(n));
    s.desktop.waiting_shown = n;
}

fn tooltip(waiting: usize) -> String {
    match waiting {
        0 => "Overworld".into(),
        n => format!("Overworld: {} for you", count(n, "thread is waiting", "threads are waiting")),
    }
}

/// A map tile seen from above: a diamond outline, with a lit centre when it is the user's turn.
fn icon(turn: bool) -> TrayIcon {
    let centre = (SIZE as f32 - 1.0) / 2.0;
    // Windows cannot tint an icon with two colours, and its taskbar may be light or dark.
    let outline = if turn && cfg!(windows) { [0x86, 0x90, 0x8A] } else { [0xE8, 0xEC, 0xE9] };
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (dx, dy) = ((x as f32 - centre).abs(), (y as f32 - centre).abs());
            let edge = (dx + dy) / std::f32::consts::SQRT_2;
            let ring = (1.9 - (edge - 8.6).abs()).clamp(0.0, 1.0);
            let dot = (if turn { 5.2 } else { 2.8 } - dx.hypot(dy)).clamp(0.0, 1.0);
            let rgb = if turn && dot > 0.0 { [0xF5, 0xB8, 0x3D] } else { outline };
            pixels.extend(rgb);
            pixels.push((ring.max(dot) * 255.0).round() as u8);
        }
    }
    TrayIcon::rgba(SIZE, SIZE, pixels).template(!turn)
}
