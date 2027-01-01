//! Ours: the mods that come with the installed client, the ones of the browser page's Options menu (web/mods.js, read by
//! build.rs). Each is put in the mods folder once, switched on or off as the page does for a new character, and replaced
//! when a later client brings a newer version. What the player switches, changes or removes afterwards stays so.

use super::{catalogue, lua, updater};
use crate::config::{self, Config, ModRef};
use crate::modpack;
use anyhow::Result;
use std::path::Path;

pub struct Bundled {
    pub id: &'static str,
    /// On from the start.
    pub on: bool,
    /// Its own switches, which make it show something once it is on.
    pub settings: &'static [&'static str],
    files: &'static [(&'static str, &'static [u8])],
}

include!(concat!(env!("OUT_DIR"), "/bundled_mods.rs"));

impl Bundled {
    fn version(&self) -> String {
        let text = self.files.iter().find(|f| f.0 == "mod.toml").and_then(|f| std::str::from_utf8(f.1).ok());
        text.and_then(|t| modpack::lua_manifest(t, self.id).ok()).map_or_else(String::new, |m| m.1)
    }

    fn put(&self, root: &Path) -> Result<()> {
        std::fs::create_dir_all(root)?;
        let work = modpack::work_dir(root, self.id)?;
        for (name, bytes) in self.files {
            let to = work.join(name);
            std::fs::create_dir_all(to.parent().unwrap_or(&work))?;
            std::fs::write(to, bytes)?;
        }
        modpack::place(&work, &root.join(self.id))
    }
}

/// At every start, before the window opens. Saves the config when it gave a mod for the first time.
pub fn settle(cfg: &mut Config) {
    if std::env::var_os("FFXI_NO_MODS").is_some() {
        return;
    }
    if give(cfg, &config::mods_dir())
        && let Err(e) = cfg.save()
    {
        log::warn!("saving the config: {e:#}");
    }
}

fn give(cfg: &mut Config, root: &Path) -> bool {
    let mut changed = false;
    for b in BUNDLED {
        let met = cfg.bundled_mods.iter().any(|id| id == b.id);
        let have = catalogue::installed(root, b.id);
        let put = match &have {
            // Removed by the player: it stays away.
            None => !met,
            Some(v) => v.is_empty() || updater::newer(&b.version(), v),
        };
        if put {
            if let Err(e) = b.put(root) {
                log::warn!("bundled mod {}: {e:#}", b.id);
                continue;
            }
            lua::grant_manifest(&root.join(b.id));
            log::info!(
                "bundled mod {} {}: {}",
                b.id,
                b.version(),
                if have.is_some() { "updated" } else { "installed" }
            );
        }
        if met {
            continue;
        }
        lua::switch_on(b.id, b.settings);
        match cfg.mods.iter_mut().find(|m| m.name == b.id) {
            Some(m) => m.enabled |= b.on,
            None => cfg.mods.push(ModRef::new(b.id, b.on)),
        }
        cfg.bundled_mods.push(b.id.to_string());
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_mods_are_all_here() {
        let on: Vec<&str> = BUNDLED.iter().filter(|b| b.on).map(|b| b.id).collect();
        let mut want =
            vec!["dialogue-bubbles", "map-overlay", "map-notes", "zone-banner", "dps", "instant-ah", "battle-text"];
        want.sort_unstable();
        let mut got = on.clone();
        got.sort_unstable();
        assert_eq!(got, want);
        assert!(BUNDLED.len() > 40, "{}", BUNDLED.len());
        for b in BUNDLED {
            assert!(!b.version().is_empty(), "{}", b.id);
            let toml = b.files.iter().find(|f| f.0 == "mod.toml").map(|f| String::from_utf8_lossy(f.1)).unwrap();
            for s in b.settings {
                assert!(toml.contains(&format!("[settings.{s}]")), "{}: no setting {s}", b.id);
            }
        }
    }

    /// The mods folder part: put once, an old copy replaced, a newer or removed one left alone.
    #[test]
    fn put_replaced_and_left_alone() {
        let root = std::env::temp_dir().join(format!("vana-bundled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let b = BUNDLED.iter().find(|b| b.id == "map-overlay").unwrap();
        b.put(&root).unwrap();
        assert_eq!(catalogue::installed(&root, b.id), Some(b.version()));
        let toml = root.join("map-overlay/mod.toml");
        let now = std::fs::read_to_string(&toml).unwrap();
        let aged = now.replace(&format!("version = \"{}\"", b.version()), "version = \"0.0.1\"");
        std::fs::write(&toml, aged).unwrap();
        assert!(updater::newer(&b.version(), &catalogue::installed(&root, b.id).unwrap()));
        b.put(&root).unwrap();
        assert_eq!(std::fs::read_to_string(&toml).unwrap(), now);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
