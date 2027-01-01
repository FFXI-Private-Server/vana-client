//! Moving windows in the classic UI (not retail): the Lua mods' windows and our Settings and Extras pages go where they
//! are dragged by an empty part, and stay there (config `classic_places`); so do the docked panels (Timers, training
//! regime, skillchains), the minimap, the Map button and the mods' bars, dragged by any part. The game's own windows
//! keep their places.

use super::World;
use std::collections::BTreeMap;

/// Our Settings and Extras pages' key; a mod's window is "mod:MOD:WINDOW", as elsewhere.
pub const SETTINGS: &str = "settings";
pub const TIMERS: &str = "panel:timers";
pub const REGIME: &str = "panel:regime";
pub const SKILLCHAINS: &str = "panel:skillchains";
pub const MINIMAP: &str = "panel:minimap";
pub const MAP_BUTTON: &str = "panel:map";

/// The mods whose HUD drawing moves as one piece ("hud:MOD": how far from its own place). Not those that drag
/// themselves (the hotbars, the target bar, the notes) nor those that stand at something in the world.
pub const HUD_MODS: [&str; 4] = ["player-bars", "swing-timer", "target-debuffs", "pad-bars"];

/// A press moves a window only once the pointer is this far from it: a click on a part is no drag.
const SLACK: f32 = 3.0;

pub fn inside(r: &[f32; 4], p: (f32, f32)) -> bool {
    p.0 >= r[0] && p.1 >= r[1] && p.0 < r[0] + r[2] && p.1 < r[1] + r[3]
}

/// Where the windows were dragged, in the menu layout's pixels, and the one being dragged.
#[derive(Default)]
pub struct Moves {
    pub places: BTreeMap<String, [f32; 2]>,
    /// The window held and where on it the pointer took it.
    hold: Option<(String, f32, f32)>,
    /// Where the press was.
    from: (f32, f32),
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
        self.from = p;
        self.moved = false;
    }

    /// Everything back where it was before it was ever dragged.
    pub fn reset(&mut self) {
        (self.places, self.hold, self.dirty) = (BTreeMap::new(), None, true);
    }

    /// These back to their places (their Position setting was changed).
    pub fn forget(&mut self, keys: &[&str]) {
        for k in keys {
            self.dirty |= self.places.remove(*k).is_some();
        }
    }

    pub fn holding(&self) -> bool {
        self.hold.is_some()
    }

    /// The held window follows the pointer until the button comes up; whether one was held.
    pub fn drag(&mut self, p: (f32, f32), moved: bool, down: bool) -> bool {
        let Some((key, dx, dy)) = &self.hold else { return false };
        let far = (p.0 - self.from.0).abs() + (p.1 - self.from.1).abs() > SLACK;
        if moved && down && (self.moved || far) {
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

/// The docked panel, minimap, Map button or mod's bars the pointer is on, as last drawn: its key and its place (a mod's
/// bars: how far they were moved).
pub fn under(w: &World, p: (f32, f32), screen_w: f32) -> Option<(String, (f32, f32))> {
    let panels = [
        (MAP_BUTTON, w.map_button.rect),
        (TIMERS, w.timers.rect()),
        (REGIME, w.regime.rect()),
        (SKILLCHAINS, w.skillchain.rect()),
        (MINIMAP, w.minimap_rect),
    ];
    for (key, r) in panels {
        if let Some(r) = r.filter(|r| inside(r, p)) {
            // A drawer slid into the screen's edge comes out under the pointer.
            let cut = r[0] < 0.0 || r[0] + r[2] > screen_w;
            return Some((key.into(), if cut { (p.0 - 30.0, p.1 - 12.0) } else { (r[0], r[1]) }));
        }
    }
    w.lua.hud_mod_under(p)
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
