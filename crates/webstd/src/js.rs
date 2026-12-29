use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
export function ws_on_main() { return typeof document !== 'undefined'; }
// Synchronous on purpose: the client reads files as it would from a disk. The main thread may not ask for an
// ArrayBuffer that way, so it takes the bytes as text.
export function ws_read(url) {
    const main = typeof document !== 'undefined';
    let x;
    // A dropped connection or a busy server is tried again; a file that is not there is not.
    for (let n = 0; ; n++) {
        x = new XMLHttpRequest();
        try {
            x.open('GET', url, false);
            if (main) x.overrideMimeType('text/plain; charset=x-user-defined'); else x.responseType = 'arraybuffer';
            x.send();
            if (x.status === 200) break;
            if (x.status && x.status < 500) return undefined;
        } catch (e) { }
        if (n === 4) return undefined;
        if (!main) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 500 << n);
    }
    if (!main) return new Uint8Array(x.response);
    const s = x.responseText, out = new Uint8Array(s.length);
    for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
    return out;
}
// The page (web/play.js) sets vanaSpawn; a worker asks it, since only the main thread is sure to answer.
export function ws_spawn(job) {
    if (typeof document !== 'undefined') globalThis.vanaSpawn(job); else globalThis.postMessage({ spawn: job });
}
"#)]
unsafe extern "C" {
    fn ws_on_main() -> bool;
    fn ws_read(url: &str) -> Option<js_sys::Uint8Array>;
    fn ws_spawn(job: u32);
}

thread_local!(static MAIN: bool = ws_on_main());

pub fn on_main() -> bool {
    MAIN.with(|m| *m)
}

pub fn read(url: &str) -> Option<Vec<u8>> {
    ws_read(url).map(|a| a.to_vec())
}

pub fn spawn(job: u32) {
    ws_spawn(job)
}
