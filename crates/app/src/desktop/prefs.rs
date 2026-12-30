//! What the window remembers between launches.

use rune::WindowPlacement;

use crate::state::Appearance;

const LIGHT: &str = "light_theme";
const PLACEMENT: &str = "window";
const CLOSING_KNOWN: &str = "knows_closing_hides";

type Rect = ((i32, i32), (u32, u32));
type Saved = ((i32, i32), (u32, u32), f64, bool, bool, Option<Rect>);

pub struct Prefs {
    store: rune::prefs::Prefs,
    pub placement: Option<WindowPlacement>,
}

impl Prefs {
    #[must_use]
    pub fn open(app_id: &str) -> Self {
        Self::from(rune::prefs::Prefs::open(app_id))
    }

    fn from(store: rune::prefs::Prefs) -> Self {
        let placement = store.get::<Saved>(PLACEMENT).map(|s| WindowPlacement {
            position: s.0,
            content_size: s.1,
            scale: s.2,
            maximized: s.3,
            full_screen: s.4,
            restore: s.5,
            ..WindowPlacement::default()
        });
        Self { store, placement }
    }

    #[must_use]
    pub fn appearance(&self) -> Appearance {
        if self.store.get(LIGHT).unwrap_or(false) { Appearance::Light } else { Appearance::Dark }
    }

    // Preferences are a convenience: a disk that refuses them must not interrupt the user.
    pub fn save_appearance(&mut self, appearance: Appearance) {
        let _ = self.store.set(LIGHT, &(appearance == Appearance::Light));
    }

    pub fn save_placement(&mut self) {
        if let Some(p) = self.placement {
            let saved: Saved = (p.position, p.content_size, p.scale, p.maximized, p.full_screen, p.restore);
            let _ = self.store.set(PLACEMENT, &saved);
        }
    }

    /// Whether the user had already been told that closing the window does not quit.
    pub fn learn_that_closing_hides(&mut self) -> bool {
        let known = self.store.get(CLOSING_KNOWN).unwrap_or(false);
        if !known {
            let _ = self.store.set(CLOSING_KNOWN, &true);
        }
        known
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_come_back() {
        let mut prefs = Prefs::from(rune::prefs::Prefs::memory());
        assert_eq!(prefs.appearance(), Appearance::Dark);
        prefs.save_appearance(Appearance::Light);
        assert_eq!(prefs.appearance(), Appearance::Light);
        assert!(!prefs.learn_that_closing_hides());
        assert!(prefs.learn_that_closing_hides());

        prefs.placement = Some(WindowPlacement { position: (10, -20), maximized: true, ..WindowPlacement::default() });
        prefs.save_placement();
        let again = Prefs::from(prefs.store);
        assert_eq!(again.placement.map(|p| (p.position, p.maximized)), Some(((10, -20), true)));
    }
}
