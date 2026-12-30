use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
export function ws_on_main() { return typeof document !== 'undefined'; }
// Synchronous on purpose: the client reads files as it would from a disk. The main thread may not ask for an
// ArrayBuffer that way, so it takes the bytes as text.
// With `len`, only that many bytes from `from` on.
export function ws_read(url, from, len) {
    const main = typeof document !== 'undefined';
    // What the page fetched ahead (web/play.js).
    const here = main && globalThis.vanaFirst?.get(decodeURIComponent(url));
    if (here) return len ? here.slice(from, from + len) : here;
    let x;
    // A dropped connection or a busy server is tried again; a file that is not there is not.
    for (let n = 0; ; n++) {
        x = new XMLHttpRequest();
        try {
            x.open('GET', url, false);
            if (main) x.overrideMimeType('text/plain; charset=x-user-defined'); else x.responseType = 'arraybuffer';
            if (len) x.setRequestHeader('Range', `bytes=${from}-${from + len - 1}`);
            x.send();
            if (x.status === 200 || x.status === 206) break;
            if (x.status && x.status < 500) return undefined;
        } catch (e) { }
        if (n === 4) return undefined;
        if (!main) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 500 << n);
    }
    // A server that knows no ranges answers with the whole file.
    const skip = len && x.status === 200 ? from : 0;
    if (!main) return len ? new Uint8Array(x.response).slice(skip, skip + len) : new Uint8Array(x.response);
    const s = x.responseText, out = new Uint8Array(len ? Math.min(len, Math.max(0, s.length - skip)) : s.length);
    for (let i = 0; i < out.length; i++) out[i] = s.charCodeAt(skip + i);
    return out;
}
// The page (web/play.js) sets vanaSpawn; a worker asks it, since only the main thread is sure to answer.
export function ws_spawn(job) {
    if (typeof document !== 'undefined') globalThis.vanaSpawn(job); else globalThis.postMessage({ spawn: job });
}
"#)]
unsafe extern "C" {
    fn ws_on_main() -> bool;
    fn ws_read(url: &str, from: f64, len: f64) -> Option<js_sys::Uint8Array>;
    fn ws_spawn(job: u32);
}

thread_local!(static MAIN: bool = ws_on_main());

pub fn on_main() -> bool {
    MAIN.with(|m| *m)
}

pub fn read(url: &str) -> Option<Vec<u8>> {
    ws_read(url, 0.0, 0.0).map(|a| a.to_vec())
}

/// `len` bytes from `from` on; fewer at the file's end.
pub fn read_part(url: &str, from: u64, len: u64) -> Option<Vec<u8>> {
    ws_read(url, from as f64, len as f64).map(|a| a.to_vec())
}

pub fn spawn(job: u32) {
    ws_spawn(job)
}
