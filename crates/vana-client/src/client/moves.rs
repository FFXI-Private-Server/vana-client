//! Moving windows in the classic UI (not retail): the Lua mods' windows and our Settings and Extras pages go where they
//! are dragged by an empty part, and stay there (config `classic_places`). The game's own windows keep their places.

use std::collections::BTreeMap;

/// Our Settings and Extras pages' key; a mod's window is "mod:MOD:WINDOW", as elsewhere.
pub const SETTINGS: &str = "settings";

/// Where the windows were dragged, in the menu layout's pixels, and the one being dragged.
#[derive(Default)]
pub struct Moves {
    pub places: BTreeMap<String, [f32; 2]>,
    /// The window held and where on it the pointer took it.
    hold: Option<(String, f32, f32)>,
    moved: bool,
    /// A drag ended since the app last took it: the places are to be saved.
    pub dirty: bool,
}

impl Moves {
    /// Where `key`'s window of this size was dragged to, kept whole on the screen.
    pub fn at(&self, key: &str, size: (f32, f32), screen: (f32, f32)) -> Option<(f32, f32)> {
        let [x, y] = *self.places.get(key)?;
        Some((x.min(screen.0 - size.0).max(0.0), y.min(screen.1 - size.1).max(0.0)))
    }

    /// The pointer at `p` takes the window drawn at `at`.
    pub fn grab(&mut self, key: &str, p: (f32, f32), at: (f32, f32)) {
        self.hold = Some((key.to_string(), p.0 - at.0, p.1 - at.1));
        self.moved = false;
    }

    pub fn holding(&self) -> bool {
        self.hold.is_some()
    }

    /// The held window follows the pointer until the button comes up; whether one was held.
    pub fn drag(&mut self, p: (f32, f32), moved: bool, down: bool) -> bool {
        let Some((key, dx, dy)) = &self.hold else { return false };
        if moved && down {
            self.places.insert(key.clone(), [(p.0 - dx).round(), (p.1 - dy).round()]);
            self.moved = true;
        }
        if !down {
            self.hold = None;
            self.dirty |= std::mem::take(&mut self.moved);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_follows_the_pointer_and_stays() {
        let mut m = Moves::default();
        assert!(!m.drag((5.0, 5.0), true, true));
        m.grab("mod:a:w", (30.0, 60.0), (16.0, 48.0));
        assert!(m.drag((130.0, 160.0), true, true));
        assert!(m.drag((130.0, 160.0), false, false));
        assert!(!m.holding() && m.dirty);
        assert_eq!(m.at("mod:a:w", (100.0, 50.0), (800.0, 600.0)), Some((116.0, 148.0)));
        // A smaller screen keeps it whole in sight.
        assert_eq!(m.at("mod:a:w", (100.0, 50.0), (200.0, 180.0)), Some((100.0, 130.0)));
        assert_eq!(m.at("mod:a:other", (100.0, 50.0), (800.0, 600.0)), None);
    }

    #[test]
    fn a_press_that_does_not_move_changes_nothing() {
        let mut m = Moves::default();
        m.grab("mod:a:w", (30.0, 60.0), (16.0, 48.0));
        m.drag((30.0, 60.0), false, true);
        m.drag((30.0, 60.0), false, false);
        assert!(m.places.is_empty() && !m.dirty);
    }
}
