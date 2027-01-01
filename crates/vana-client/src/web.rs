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
    #[wasm_bindgen(js_namespace = globalThis, js_name = vanaLost)]
    fn page_lost();
}

/// The server is gone: the page closes the game and offers a new start.
pub(crate) fn lost() {
    page_lost();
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

/// The character that is playing, for the page to keep its files on the server: the account, the code of this login,
/// the character's id and the folder of its files, a line each. Empty before one is chosen.
#[wasm_bindgen]
pub fn web_who() -> String {
    WHO.lock().map(|w| w.clone()).unwrap_or_default()
}

/// Whether the character web_who names is still in the game: the page ends its website login with it.
#[wasm_bindgen]
pub fn web_playing() -> bool {
    PLAYING.load(std::sync::atomic::Ordering::Acquire)
}

static PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn left() {
    PLAYING.store(false, std::sync::atomic::Ordering::Release);
}

/// The page has a log-in form of its own over the game's (phones: real fields, which bring up the keyboard and the
/// saved passwords). The game then tells it where the log-in is instead of showing its errors itself.
#[wasm_bindgen]
pub fn web_form(on: bool) {
    *FORM.lock().unwrap() = on.then(Form::default);
}

/// None when the log-in screen is not up, else JSON: { busy, error, name, remember, saved }.
#[wasm_bindgen]
pub fn web_login_screen() -> Option<String> {
    FORM.lock().unwrap().as_ref().and_then(|f| f.screen.clone())
}

/// The form was sent. An empty password is the remembered one.
#[wasm_bindgen]
pub fn web_login(name: String, password: String, code: String, remember: bool) {
    if let Some(f) = FORM.lock().unwrap().as_mut() {
        f.sent = Some(Login { name, password, code, remember });
    }
}

#[derive(Default)]
pub(crate) struct Form {
    pub screen: Option<String>,
    pub sent: Option<Login>,
    pub error: String,
}

pub(crate) struct Login {
    pub name: String,
    pub password: String,
    pub code: String,
    pub remember: bool,
}

pub(crate) static FORM: std::sync::Mutex<Option<Form>> = std::sync::Mutex::new(None);

static WHO: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub(crate) fn chosen(account: u32, code: &[u8; 16], character: u32, dir: &std::path::Path) {
    let code: String = code.iter().map(|b| format!("{b:02x}")).collect();
    if let Ok(mut w) = WHO.lock() {
        *w = format!("{account}\n{code}\n{character}\n{}", dir.display());
    }
    PLAYING.store(true, std::sync::atomic::Ordering::Release);
}

/// The character's files came from the server: the game reads them again before it writes any.
#[wasm_bindgen]
pub fn web_reread() {
    REREAD.store(true, std::sync::atomic::Ordering::Release);
}

static REREAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn take_reread() -> bool {
    REREAD.swap(false, std::sync::atomic::Ordering::AcqRel)
}

/// The browser took the graphics device away (the computer slept, its graphics process ended): asks for a new one, which
/// the game takes at its next frame (client/relight.rs). The connection to the server goes on meanwhile.
#[wasm_bindgen]
pub async fn web_regain() -> Result<(), JsValue> {
    crate::render::prepare_web().await.map_err(|e| JsValue::from(format!("{e:#}")))?;
    REGAIN.store(1, std::sync::atomic::Ordering::Release);
    Ok(())
}

/// Whether the game draws on the device web_regain asked for.
#[wasm_bindgen]
pub fn web_regained() -> bool {
    REGAIN.load(std::sync::atomic::Ordering::Acquire) == 2
}

/// 1: a new device waits for the game; 2: the game has it.
static REGAIN: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(crate) fn take_regain() -> bool {
    REGAIN.compare_exchange(1, 0, std::sync::atomic::Ordering::AcqRel, std::sync::atomic::Ordering::Acquire).is_ok()
}

pub(crate) fn regained() {
    REGAIN.store(2, std::sync::atomic::Ordering::Release);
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
    weblua::link();
    crate::render::prepare_web().await.map_err(|e| JsValue::from(format!("{e:#}")))?;
    let mut cfg = config::Config::load();
    cfg.game_dir = std::fs::GAME.into();
    cfg.installed = true;
    // Mods switched before each character had its own: every character starts from those.
    if cfg.mods.iter().any(|m| !m.per_character) {
        cfg.mods.iter_mut().for_each(|m| m.per_character = true);
        if let Err(e) = cfg.save() {
            log::warn!("saving the config: {e:#}");
        }
    }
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

/// The mods that come with the page (web/mods.py): a JSON object of "folder/file" to its text, put where installed mods
/// are. They are not kept in the browser: each visit has the page's own. `always`: those with no switch.
#[wasm_bindgen]
pub fn web_mods(files: &str, always: Vec<String>) {
    match serde_json::from_str::<std::collections::BTreeMap<String, String>>(files) {
        Ok(all) => {
            for (path, text) in all {
                std::fs::put(&config::mods_dir().join(path).to_string_lossy(), text.into_bytes());
            }
            *ALWAYS.lock().unwrap() = always;
        }
        Err(e) => log::warn!("the page's mods: {e}"),
    }
}

/// The page's Options menu: mods to switch, waiting for the character to be in the world.
static SWITCHES: std::sync::Mutex<Vec<Switch>> = std::sync::Mutex::new(Vec::new());
/// The character in the world, then the names of its mods that are on.
static MODS_ON: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);

/// A mod's switch on the page. `settings` are the ones (all off or on) that make it show something.
pub struct Switch {
    pub id: String,
    pub on: bool,
    pub settings: Vec<String>,
}

#[wasm_bindgen]
pub fn web_mod(id: String, on: bool, settings: Vec<String>) {
    SWITCHES.lock().unwrap().push(Switch { id, on, settings });
}

/// The mods that are always on and have no switch, as the page says (mods.js); empty until it gave their files.
static ALWAYS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn always() -> Vec<String> {
    ALWAYS.lock().unwrap().clone()
}

pub fn take_switches() -> Vec<Switch> {
    std::mem::take(&mut SWITCHES.lock().unwrap())
}

/// Which mods are on for character `name` (`key` in ModRef::on), for the page's menu to follow (the game's own Mods
/// window switches them too).
pub fn show_mods(mods: &[config::ModRef], name: &str, key: &str, job: Option<&str>) {
    let now = || {
        let on = mods.iter().filter(|m| m.active(Some(key), job) == Some(true));
        std::iter::once(name).chain(on.map(|m| m.name.as_str()))
    };
    let mut held = MODS_ON.lock().unwrap();
    if !held.as_ref().is_some_and(|h| h.iter().map(String::as_str).eq(now())) {
        *held = Some(now().map(str::to_string).collect());
    }
}

/// None until the character is in the world.
#[wasm_bindgen]
pub fn web_mods_on() -> Option<Vec<String>> {
    MODS_ON.lock().unwrap().clone()
}
