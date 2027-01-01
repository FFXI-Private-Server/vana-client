//! The browser takes a page's graphics device away when the computer sleeps or its graphics process ends. The page asks
//! for a new one (web.rs web_regain) and this moves the running game over to it: what was on the old device is dropped and
//! made again, most of it where it is next drawn; the zone is read again. The session with the server is not touched.

use super::*;
use anyhow::Context;

impl App {
    pub(super) fn relight(&mut self) {
        let Some(old) = self.gfx.take() else { return };
        let window = old.window.clone();
        drop(old);
        let instance = crate::render::web_instance();
        let made = instance
            .create_surface(window.clone())
            .map_err(anyhow::Error::from)
            .and_then(|s| Ok((Gpu::with_adapter(instance, Some(&s), &self.cfg.gpu)?, s)))
            .and_then(|(gpu, s)| self.open_gfx(window, gpu, s).context("the canvas does not take this GPU"));
        match made {
            Ok(g) => self.gfx = Some(g),
            Err(e) => {
                log::error!("graphics: no new device: {e:#}");
                return;
            }
        }
        self.next_frame = Some(Instant::now());
        if let Some(gu) = self.game_ui.as_mut() {
            gu.relight();
        }
        self.egui_deltas = Default::default();
        (self.modern, self.portraits) = (None, Default::default());
        (self.recorder, self.post_fx, self.movie) = (None, None, None);
        (self.screen_fx, self.screen_fx_world, self.screen_fx_zone) = (None, None, None);
        (self.effects_gpu, self.scene_scale, self.upscale, self.upscale_supported) = (None, None, None, None);
        (self.gpu_time, self.gpu_time_checked) = (None, false);
        // The lobby's scenes load again when their screen is up.
        let fly = self.flyover.take();
        self.stop_fly(fly);
        let fly = self.nation.fly.take().map(|f| f.1);
        self.stop_fly(fly);
        self.nation = NationShow::default();
        for fx in
            [self.select.as_mut().and_then(|s| s.effects()), self.creator.as_mut().and_then(|c| c.effects.as_mut())]
        {
            for c in fx.map(|fx| fx.stop_sounds()).unwrap_or_default() {
                let Some(a) = &mut self.audio else { break };
                play_fx_sound(a, c);
            }
        }
        (self.select, self.creator, self.dancer_loading) = (None, None, None);
        self.select_key.clear();
        for s in [&mut self.flyover_state, &mut self.select_state, &mut self.creator_state] {
            if *s != LoadState::Loading {
                *s = LoadState::Idle;
            }
        }
        if let Some((zone, scene)) = self.relight_world() {
            let bump = self.cfg.tool("0017") != 0 && scene != 182;
            match self.game_data() {
                Ok((index, keys)) => self.spawn(move || {
                    Task::ZoneLoaded(zone, scene, load_zone_data(&index, &keys, zone, scene, bump, false).map(Box::new))
                }),
                Err(e) => self.status = format!("{e:#}"),
            }
        }
        log::info!("graphics: on the new device");
        crate::web::regained();
    }

    /// Drops the world's part; the zone and scene to read again, unless a load is on its way anyway.
    fn relight_world(&mut self) -> Option<(u16, u16)> {
        let Phase::World(w) = &mut self.phase else { return None };
        w.renderer = None;
        // A zone loaded ahead was on the old device; one a zone-in waits for goes on.
        if w.preload.as_ref().is_some_and(|p| !p.claimed) {
            w.preload = None;
        }
        for a in w.actors.values_mut() {
            a.gpu = None;
        }
        if let Some(l) = w.effects.zone_lib() {
            w.effects.switch_zone(l, false);
        }
        w.zone_hold = None;
        if w.loading.is_some() {
            return None;
        }
        let (zone, scene) = w.zone.zip(w.scene)?;
        (w.loading, w.loading_scene, w.relit) = (Some(zone), scene, true);
        Some((zone, scene))
    }
}
