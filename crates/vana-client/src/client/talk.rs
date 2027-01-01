//! Ours (not retail): where a typed line without a command goes. While K.O.'d the game refuses Say, Shout and Yell, so
//! such a line goes to the linkshell instead. New characters start with the linkshell as their chat mode once their
//! first linkpearl is equipped; theirs is kept with their macros (chatmode.dat), so it follows them everywhere.

use super::{World, chatctrl, textcmd};
use std::path::{Path, PathBuf};

const SAY: u8 = 2;
const LS1: u8 = 6;
const LS2: u8 = 0xc;
const FILE: &str = "chatmode.dat";
/// Seconds played up to which a character is new.
const NEW: u32 = 3600;

/// The character's kept chat mode: the folder it was read from, and the mode once it has one.
#[derive(Default)]
pub struct Kept {
    dir: Option<PathBuf>,
    mode: Option<u8>,
}

/// A channel that may be a character's default from one day to the next: a tell or a shout is for a moment.
fn lasting(mode: u8) -> bool {
    matches!(mode, SAY | 5 | LS1 | 0xb | LS2)
}

fn read(dir: &Path) -> Option<u8> {
    let text = std::fs::read(dir.join(FILE)).ok()?;
    std::str::from_utf8(&text).ok()?.trim().parse().ok().filter(|&m| lasting(m))
}

/// The mode a line is sent in: Say, Shout and Yell become the equipped linkshell while dead.
fn route(mode: u8, dead: bool, ls: [bool; 2]) -> u8 {
    match (mode, dead, ls) {
        (SAY | 3 | 9, true, [true, _]) => LS1,
        (SAY | 3 | 9, true, [false, true]) => LS2,
        _ => mode,
    }
}

fn shells(w: &World) -> [bool; 2] {
    [chatctrl::ls_on(w, 1), chatctrl::ls_on(w, 2)]
}

/// The chat mode as it is right now.
pub(super) fn mode(w: &World) -> u8 {
    route(w.chat_mode, w.dead() && !w.opts.dead_commands, shells(w))
}

/// What goes before a line without a command. A server command (!help) never goes to a linkshell: mistyped, everyone
/// there would read it.
pub(super) fn prefix(w: &World, line: &str) -> String {
    let mode = mode(w);
    if line.starts_with('!') && matches!(mode, LS1 | LS2) {
        textcmd::mode_prefix(SAY).into()
    } else if mode == w.chat_mode {
        w.chat_prefix.clone()
    } else {
        textcmd::mode_prefix(mode).into()
    }
}

/// Whether the channel of a sent line becomes the default: not one that only stands in while dead, nor a server command.
pub(super) fn sticks(w: &World, mode: u8, msg: &str) -> bool {
    !msg.starts_with('!') && !(matches!(mode, LS1 | LS2) && self::mode(w) != w.chat_mode)
}

/// The mode a character without a kept one starts with, once it is known.
fn first(played: Option<u32>, ls: [bool; 2]) -> Option<u8> {
    played.filter(|&s| s < NEW)?;
    match ls {
        [true, _] => Some(LS1),
        [_, true] => Some(LS2),
        _ => None,
    }
}

/// Each frame: reads the character's mode (`again`: its files were replaced), gives a new one the linkshell, and keeps
/// what the player changes it to. Characters from before this keep starting with Say.
pub(super) fn tick(w: &mut World, again: bool) {
    let Some(dir) = w.macros.as_ref().map(|m| m.dir().to_path_buf()) else { return };
    if again || w.talk.dir.as_ref() != Some(&dir) {
        if let Some(m) = read(&dir) {
            w.talk.mode = Some(m);
            if w.chat_mode != m {
                textcmd::set_chat_mode(w, m, None);
            }
        } else if w.talk.dir.as_ref() != Some(&dir) {
            w.talk.mode = None;
        }
        w.talk.dir = Some(dir.clone());
    }
    let now = match w.talk.mode {
        Some(_) => w.chat_mode,
        None => {
            let Some(m) = first(w.play_time.map(|p| p.0), shells(w)) else { return };
            textcmd::set_chat_mode(w, m, None);
            m
        }
    };
    if w.talk.mode != Some(now) && lasting(now) {
        w.talk.mode = Some(now);
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(FILE), now.to_string())) {
            log::warn!("{FILE} not saved: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dead_talk_goes_to_the_linkshell() {
        for m in [SAY, 3, 9] {
            assert_eq!(route(m, true, [true, true]), LS1);
            assert_eq!(route(m, true, [false, true]), LS2);
            assert_eq!(route(m, true, [false, false]), m);
            assert_eq!(route(m, false, [true, true]), m);
        }
        // Tell, party, Unity and the linkshells work while dead.
        for m in [4, 5, LS1, 0xb, LS2] {
            assert_eq!(route(m, true, [true, true]), m);
        }
    }

    #[test]
    fn new_characters_start_in_the_linkshell() {
        assert_eq!(first(Some(0), [true, false]), Some(LS1));
        assert_eq!(first(Some(60), [false, true]), Some(LS2));
        assert_eq!(first(Some(60), [false, false]), None);
        assert_eq!(first(Some(NEW), [true, false]), None);
        assert_eq!(first(None, [true, false]), None);
    }

    #[test]
    fn kept_file() {
        let dir = std::env::temp_dir().join(format!("talk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read(&dir), None);
        for (text, want) in
            [("6", Some(LS1)), ("2", Some(SAY)), ("12", Some(LS2)), ("4", None), ("3", None), ("x", None), ("", None)]
        {
            std::fs::write(dir.join(FILE), text).unwrap();
            assert_eq!(read(&dir), want, "{text}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
