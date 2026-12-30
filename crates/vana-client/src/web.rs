//! The browser build's way in (docs/web.md): web/play.js calls these.

use crate::{client, config};
use wasm_bindgen::prelude::*;
use winit::platform::web::EventLoopExtWebSys;

struct ConsoleLog;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = log)]
    fn console_log(s: &str);
    #[wasm_bindgen(js_namespace = console, js_name = warn)]
    fn console_warn(s: &str);
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(s: &str);
}

impl log::Log for ConsoleLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= if m.target().starts_with("vana_client") { log::Level::Info } else { log::Level::Warn }
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            let s = format!("[{}] {}", r.target(), r.args());
            match r.level() {
                log::Level::Error => console_error(&s),
                log::Level::Warn => console_warn(&s),
                _ => console_log(&s),
            }
        }
    }
    fn flush(&self) {}
}

/// Every thread, the main one first: panics and the log go to the console.
#[wasm_bindgen]
pub fn web_init() {
    console_error_panic_hook::set_once();
    if log::set_logger(&ConsoleLog).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

/// Takes `mb` of memory from the browser and gives it to the allocator (which never hands any back), before other
/// threads run.
#[wasm_bindgen]
pub fn web_room(mb: usize) {
    let mut room = Vec::<u8>::new();
    if room.try_reserve_exact(mb << 20).is_err() {
        log::warn!("no {mb} MB of memory at once");
    }
    std::hint::black_box(&room);
}

/// A file kept from an earlier visit (settings, macros).
#[wasm_bindgen]
pub fn web_put(path: &str, bytes: Vec<u8>) {
    std::fs::put(path, bytes);
}

/// What was written since the last call, for the page to keep: [path, bytes or null] pairs.
#[wasm_bindgen]
pub fn web_changed() -> js_sys::Array {
    std::fs::take_changed()
        .into_iter()
        .map(|(p, b)| {
            let bytes = b.map_or(JsValue::NULL, |b| js_sys::Uint8Array::from(b.as_slice()).into());
            JsValue::from(js_sys::Array::of2(&p.into(), &bytes))
        })
        .collect()
}

/// A phone's first visit: Interface Size in percent and its screen, for web_start's config.
static PHONE: std::sync::Mutex<Option<[u32; 3]>> = std::sync::Mutex::new(None);

#[wasm_bindgen]
pub fn web_phone(interface: u32, width: u32, height: u32) {
    *PHONE.lock().unwrap() = Some([interface, width, height]);
}

/// Starts the client: `base` is where the game's files are, `list` their manifest ("size path" lines), `server` the
/// server's address.
#[wasm_bindgen]
pub async fn web_start(base: String, list: String, server: String) -> Result<(), JsValue> {
    std::net::set_server(server.parse().map_err(|_| JsValue::from("the server's address is not one"))?);
    std::fs::set_manifest(&base, &list);
    crate::render::prepare_web().await.map_err(|e| JsValue::from(format!("{e:#}")))?;
    let mut cfg = config::Config::load();
    cfg.game_dir = std::fs::GAME.into();
    cfg.installed = true;
    if let Some([interface, w, h]) = PHONE.lock().unwrap().take() {
        cfg.phone(interface, [w, h]);
        if let Err(e) = cfg.save() {
            log::warn!("saving the config: {e:#}");
        }
    }
    let event_loop = winit::event_loop::EventLoop::new().map_err(|e| JsValue::from(e.to_string()))?;
    event_loop.spawn_app(client::web_app(cfg));
    Ok(())
}
