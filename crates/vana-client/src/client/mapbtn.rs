//! The Map button in the classic UI (ours, not retail; the modern UI's is modern/minor.rs): at the top left, or where
//! the player dragged it (client/moves.rs). It opens the Map Overlay; while that is open, the whole map and Close.

use super::World;
use super::game_ui::GameUi;
use super::{map, moves};

const H: f32 = 30.0;
const PAD: f32 = 12.0;

/// The button's frame and its parts as last drawn.
#[derive(Default)]
pub struct MapButton {
    pub rect: Option<[f32; 4]>,
    parts: Vec<[f32; 4]>,
}

/// Under the HUD and every window.
pub fn draw(gu: &mut GameUi, w: &World, sw: f32, sh: f32) -> MapButton {
    let mut out = MapButton::default();
    if w.map.is_some() || w.cnq.is_some() || w.over_note.is_some() || super::event::active(w) {
        return out;
    }
    let labels: &[&str] = if map::overlay_open(w) { &["Full map", "Close"] } else { &["Map"] };
    let widths: Vec<f32> = labels.iter().map(|l| gu.text_width(l).ceil() + 2.0 * PAD).collect();
    let width = widths.iter().sum::<f32>().max(56.0);
    let (x, y) = w.lua.moves.at(moves::MAP_BUTTON, (width, H), (sw, sh)).unwrap_or((16.0, 14.0));
    gu.frame(x, y, width, H);
    let mut at = x + (width - widths.iter().sum::<f32>()) / 2.0;
    for (l, lw) in labels.iter().zip(&widths) {
        gu.text(l, at + PAD, y + 7.0, 0, [0x80; 4]);
        out.parts.push([at, y, *lw, H]);
        at += lw;
    }
    out.rect = Some([x, y, width, H]);
    out
}

/// A click on it, unless a window over it has the spot; its rect for the world-click blockers.
pub fn pointer(
    w: &mut World,
    gu: &GameUi,
    p: Option<(f32, f32)>,
    clicked: bool,
    over: &[[f32; 4]],
) -> Option<[f32; 4]> {
    let r = w.map_button.rect?;
    let Some(p) = p else { return Some(r) };
    if !moves::inside(&r, p) || over.iter().any(|o| moves::inside(o, p)) {
        return Some(r);
    }
    gu.hover.set(true);
    if clicked && let Some(k) = w.map_button.parts.iter().position(|r| moves::inside(r, p)) {
        let whole = k == 0 && map::overlay_open(w);
        map::button(w);
        if whole {
            map::toggle(w);
        }
    }
    Some(r)
}
