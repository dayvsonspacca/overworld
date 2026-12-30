//! Dark, light, or whatever the system uses.

use rune::{El, Tx};
use rune_kit::SegmentedControl;

use super::section;
use crate::state::{Appearance, State};
use crate::theme::Look;

const CHOICES: [(Appearance, &str); 3] =
    [(Appearance::Dark, "Dark"), (Appearance::Light, "Light"), (Appearance::System, "System")];

fn choose(s: &mut State, appearance: Appearance) {
    s.appearance = appearance;
    if let Some(prefs) = &mut s.desktop.prefs {
        prefs.save_appearance(appearance);
    }
}

pub fn view(s: &State, t: Look) -> El {
    let control = SegmentedControl::new(
        &CHOICES.map(|(_, name)| name),
        CHOICES.iter().position(|(appearance, _)| *appearance == s.appearance),
    )
    .key("appearance")
    .label("Appearance")
    .segment_size(72.0, 28.0)
    .on_pick(|s: &mut State, i, _: &mut Tx| {
        if let Some((appearance, _)) = CHOICES.get(i) {
            choose(s, *appearance);
        }
    })
    .build(t);
    section(t, "Appearance", None, Some(control))
}
