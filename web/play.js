// Starts the browser client: checks the browser, starts the workers its threads run on, loads the file list and the
// kept settings, then hands the canvas over.
import init, * as vana from './pkg/vana_client.js';
import { begin, choose, fill, firstLook, phone, touch } from './touch.js';
import * as mods from './mods.js';
import { keeper } from './kept.js';
import * as session from './session.js';
import * as login from './login.js';

let playing = false, drawn = false, last = '';
const say = (t) => { document.getElementById('say').textContent = t; };
const SERVER = '64.111.48.22';
// The test version at /beta/ uses the game's files of /play/ and keeps settings of its own, at first a copy of those.
const beta = location.pathname.startsWith('/beta/');
const FILES = beta ? '/play/files' : 'files';
if (beta) { document.title = `Beta: ${document.title}`; document.querySelector('.brand').append(' beta'); }
mods.menu();

// The desktop's graphics API lets a shader sample textures behind any condition; WGSL asks for this to say so.
if (globalThis.GPUDevice) {
  const make = GPUDevice.prototype.createShaderModule;
  GPUDevice.prototype.createShaderModule = function (d) {
    const m = make.call(this, { ...d, code: `diagnostic(off, derivative_uniformity); ${d.code}` });
    m.getCompilationInfo?.().then(({ messages }) => {
      for (const e of messages) if (e.type === 'error') graphics(`shader ${d.label || '?'}, line ${e.lineNum}: ${e.message} | ${d.code.split('\n')[e.lineNum - 1]?.trim().slice(0, 120) ?? ''}`);
    }, () => {});
    return m;
  };
  // On graphics the browser took away, a buffer to be filled at once throws where everything else fails quietly, and the
  // game would stop before it gets new ones (regain): it fills this one for nothing.
  const buffer = GPUDevice.prototype.createBuffer;
  GPUDevice.prototype.createBuffer = function (d) {
    try { return buffer.call(this, d); } catch (e) {
      if (!d.mappedAtCreation) throw e;
      report(`buffer of ${d.size}: ${e.message}`);
      const b = buffer.call(this, { label: d.label, size: d.size, usage: d.usage });
      b.getMappedRange = (at = 0, size = d.size - at) => new ArrayBuffer(size);
      b.unmap = () => {};
      return b;
    }
  };
}

// What went wrong, each once. A phone shows it: nobody can open a console there.
const wrong = new Set();
function report(t) {
  if (wrong.size >= 12 || wrong.has(t)) return;
  wrong.add(t);
  console.warn('report:', t);
  if (!phone) return;
  const box = document.getElementById('report');
  box.hidden = false;
  const room = memory ? `${memory.buffer.byteLength >> 20} of ${limit >> 4} MB` : 'no memory yet';
  box.querySelector('pre').textContent = [`${navigator.userAgent.match(/(OS|Android|CriOS|Version)[ /][\d_.]+/g)?.join(' ') ?? '?'}, ${card}, ${innerWidth}x${innerHeight}, ${room}, ${Math.round(performance.now() / 1000)} s, ${drawn ? 'drawn' : 'not drawn'}`, ...wrong].map((l) => l.slice(0, 600)).join('\n\n');
}
const graphics = report;
/** Where the program broke: its functions by number (the build keeps their names here at home). */
const place = (e) => (e?.stack ?? '').split('\n').map((l) => l.match(/wasm-function\[(\d+)\]/)?.[1] ?? l.match(/^[^@(]*/)[0].trim().slice(-24)).filter(Boolean).slice(0, 16).join(' < ');
let limit = 0;
let card = '';

const free = [], waiting = [];
let compiled, memory;

/** A thread stopped, and the whole game with it: the first to say so is the cause, what follows is not. */
function threadBroke(e) {
  trouble(e.message);
  report(`thread: ${e.message} at ${place(e)}`);
}

function worker() {
  const w = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
  w.onmessage = ({ data }) => {
    if (data.broke) return threadBroke(data.broke);
    if (data.spawn !== undefined) return globalThis.vanaSpawn(data.spawn);
    // Ready, or done with its job: the next one, or back to the free ones.
    const job = waiting.shift();
    if (job !== undefined) w.postMessage({ job }); else free.push(w);
  };
  w.onerror = (e) => console.error('worker', e.message, e.filename, e.lineno);
  w.postMessage({ compiled, memory });
}

globalThis.vanaSpawn = (job) => {
  const w = free.pop();
  if (w) return w.postMessage({ job });
  waiting.push(job);
  worker();
};

// Settings, kept in this browser.
const store = (name) => new Promise((ok, no) => {
  const r = indexedDB.open(name, 1);
  r.onupgradeneeded = () => r.result.createObjectStore('files');
  r.onsuccess = () => ok(r.result);
  r.onerror = () => no(r.error);
});

/** A character's own files (macros, equipment sets, map markers): /beta and /play keep them in one place. */
const own = (path) => /\/user\//i.test(path);
const filled = (bytes) => { let n = 0; for (const b of bytes) if (b) n++; return n; };

let kept;
async function restore() {
  try {
    const all = (q) => new Promise((ok, no) => { q.onsuccess = () => ok(q.result); q.onerror = () => no(q.error); });
    const read = async (from) => { const s = from.transaction('files').objectStore('files'); const [k, v] = await Promise.all([all(s.getAllKeys()), all(s.getAll())]); return new Map(k.map((p, i) => [p, v[i]])); };
    const main = await store('ffxi-online');
    const files = await read(main);
    let db = main;
    if (beta) {
      db = await store('ffxi-online-beta');
      const here = await read(db);
      const s = db.transaction('files', 'readwrite').objectStore('files');
      if (!here.size) for (const [k, v] of files) if (!own(k)) s.put(v, k);
      if (here.size) for (const k of files.keys()) if (!own(k)) files.delete(k);
      const old = [];
      for (const [k, v] of here) {
        if (!own(k)) { files.set(k, v); continue; }
        // From when /beta had its own: the one with more in it stays.
        if (!files.has(k) || filled(v) > filled(files.get(k))) { files.set(k, v); old.push([k, v]); }
        s.delete(k);
      }
      if (old.length) { const m = main.transaction('files', 'readwrite').objectStore('files'); for (const [k, v] of old) m.put(v, k); }
    }
    kept = await keeper({
      who: () => vana.web_who(),
      put: (k, v) => { vana.web_put(k, v); main.transaction('files', 'readwrite').objectStore('files').put(v, k); },
      reread: () => vana.web_reread(),
    }).catch((e) => console.warn('macros stay in this browser:', e));
    for (const [k, v] of files) { vana.web_put(k, v); if (own(k)) kept?.has(k, v); }
    // Without this a browser that runs out of space may throw the files away.
    navigator.storage?.persist?.().catch(() => {});
    return { main, db };
  } catch (e) {
    console.warn('settings are not kept in this browser:', e);
  }
}

function keep(stores) {
  if (!stores) return;
  const changed = vana.web_changed();
  for (const [db, list] of [[stores.main, changed.filter(([p]) => own(p))], [stores.db, changed.filter(([p]) => !own(p))]]) {
    if (!list.length) continue;
    const s = db.transaction('files', 'readwrite').objectStore('files');
    for (const [path, bytes] of list) {
      if (bytes) s.put(bytes, path); else s.delete(path);
      if (own(path)) kept?.has(path, bytes);
    }
  }
}

/** A step that goes over the network: three tries, and the message says which it was. */
async function tries(what, f) {
  for (let n = 1; ; n++) {
    try { return await f(n); } catch (e) {
      if (n === 3) throw new Error(`${what} (${e.message || e})`);
      console.warn(what, e);
      await new Promise((ok) => setTimeout(ok, n * 1500));
    }
  }
}

// How much of the start is here: bytes, unpacked.
const got = { now: 0, all: 0, known: false };
const tell = () => { if (playing && !drawn) say(!got.known ? 'Loading the game…' : got.now < got.all ? `Loading the game… ${Math.floor(got.now / got.all * 100)}%` : 'Starting the game…'); };
async function count(answer, add) {
  for (const from = answer.body.getReader(); ;) {
    const { done, value } = await from.read();
    if (done) return;
    add(value.length);
    tell();
  }
}

/** The three downloads of a start, all at once: the list of the game's files, the program, and the files the title and
 * log-in screens read (first.txt), which the client would otherwise ask for one after another. */
let coming;
function download() {
  if (coming) return coming;
  const list = tries('The list of the game’s files didn’t load.', async () => {
    const a = await fetch(`${FILES}/manifest.txt`, { cache: 'no-cache' });
    if (!a.ok) throw new Error('The game’s files are being updated. Please try again in a few minutes.');
    const text = await a.text();
    // The files are kept by the browser under this version's address, so an update is never mixed with older ones.
    return { text, base: new URL(`${FILES}/v${Math.floor(Date.parse(a.headers.get('last-modified')) / 1000) || 0}`, location.href).href };
  });
  const size = import('./pkg/size.js').then((m) => m.program, () => 43e6).then((n) => { got.all += n; });
  const program = (async () => {
    await size;
    return tries('The game program didn’t load.', async () => {
      const a = await fetch(new URL('./pkg/vana_client_bg.wasm', import.meta.url));
      let seen = 0;
      // The answer itself goes to the compiler: the browser keeps what it compiled only for that one.
      count(a.clone(), (n) => { seen += n; got.now += n; }).catch(() => { got.now -= seen; });
      return WebAssembly.compileStreaming(a);
    });
  })();
  const first = (async () => {
    const [{ text, base }, names] = [await list, await fetch('first.txt').then((a) => a.text())];
    const sizes = new Map(text.split('\n').map((l) => { const at = l.indexOf(' '); return [l.slice(at + 1), +l.slice(0, at)]; }));
    const todo = names.split('\n').filter((n) => sizes.has(n)).sort((a, b) => sizes.get(b) - sizes.get(a));
    for (const n of todo) got.all += sizes.get(n);
    await size;
    got.known = true;
    globalThis.vanaFirst = new Map();
    await Promise.all(Array.from({ length: 8 }, async () => {
      for (let n; (n = todo.shift());) {
        try {
          const b = await (await fetch(`${base}/${n.split('/').map(encodeURIComponent).join('/')}`)).arrayBuffer();
          if (b.byteLength === sizes.get(n)) vanaFirst.set(`${base}/${n}`, new Uint8Array(b));
        } catch (e) { console.warn(n, e); } // the client asks for it again itself
        got.now += sizes.get(n);
        tell();
      }
    }));
  })();
  coming = Promise.all([list, program, first]);
  // Failed: the next press of the button starts over.
  coming.catch(() => { coming = undefined; got.now = got.all = 0; got.known = false; });
  return coming;
}

/** The page's own words over the game again: something went wrong. */
function fail(t) {
  document.getElementById('wait').hidden = false;
  say(t);
  again.hidden = false;
  over = true;
  awake?.release().catch(() => {});
}
/** The browser took the graphics away (the computer slept, or the page was out of sight for long): the game gets new ones
 * and goes on where it was, still connected. Not while the page is out of sight, when they could go again. */
let regaining = false, lostAgain = '';
const losses = [];
const pause = (ms) => new Promise((ok) => setTimeout(ok, ms));
const inSight = () => new Promise((ok) => {
  if (!document.hidden) return ok();
  const seen = () => { if (!document.hidden) { document.removeEventListener('visibilitychange', seen); ok(); } };
  document.addEventListener('visibilitychange', seen);
});
async function regain(why) {
  if (over) return;
  if (regaining) { lostAgain = why; return; }
  const stopped = (t) => fail(`The graphics stopped. Reload to log in again. If it keeps happening, close other apps and tabs. (${t})`);
  if (!drawn) return stopped(why);
  console.warn('the graphics stopped:', why);
  regaining = true;
  document.getElementById('wait').hidden = false;
  say('Getting the picture back…');
  for (let n = 0, late = 0; ; n++) {
    lostAgain = '';
    await inSight();
    while (losses.length && performance.now() - losses[0] > 300000) losses.shift();
    if (n === 15 || late === 2 || losses.length === 4) return stopped(why);
    try {
      await vana.web_regain();
      // The game takes them at its next frame, which waits while the page is out of sight.
      for (let k = 0; k < 100 && !vana.web_regained() && !lostAgain; k++) { await pause(100); await inSight(); }
      if (vana.web_regained() && !lostAgain) break;
      if (!lostAgain) late++;
    } catch (e) { why = e.message || String(e); }
    if (lostAgain) why = lostAgain;
    await pause(1000);
  }
  losses.push(performance.now());
  regaining = false;
  document.getElementById('wait').hidden = true;
  document.getElementById('game').focus();
  stayAwake();
}
const again = document.getElementById('again');
again.onclick = () => { over = true; location.reload(); };

// A hidden tab gets no animation frames, and the game runs on them: chat, its alert sounds and the character would stand
// still until the player comes back. There it gets a few a second from a worker, whose timers the browser does not slow
// down (web.rs gives the game's own timer the same). Not on a phone, which puts a hidden page to sleep to spare its battery.
if (!phone) {
  const real = requestAnimationFrame.bind(window), stop = cancelAnimationFrame.bind(window);
  const waiting = new Map();
  window.requestAnimationFrame = (f) => {
    const id = real((t) => { waiting.delete(id); f(t); });
    waiting.set(id, f);
    return id;
  };
  window.cancelAnimationFrame = (id) => { waiting.delete(id); stop(id); };
  const url = URL.createObjectURL(new Blob(['let t; onmessage = ({ data }) => { clearInterval(t); if (data) t = setInterval(() => postMessage(0), data); };'], { type: 'text/javascript' }));
  const pulse = new Worker(url);
  pulse.onmessage = () => {
    if (!document.hidden || regaining) return;
    for (const [id, f] of [...waiting]) { waiting.delete(id); stop(id); f(performance.now()); }
  };
  const turn = () => pulse.postMessage(document.hidden ? 200 : 0);
  document.addEventListener('visibilitychange', turn);
  turn();
}

// The screen stays on while the game runs: a controller's buttons do not count as use of the computer, so it would go to
// sleep in the middle of play and take the graphics with it. The browser lets go whenever the page is out of sight.
let awake, asking = false, over = false;
async function stayAwake() {
  if (asking || over || !drawn || document.hidden || (awake && !awake.released)) return;
  asking = true;
  try {
    awake = await navigator.wakeLock.request('screen');
    if (over) awake.release();
  } catch (e) { console.warn('the screen may turn off:', e.message); }
  asking = false;
}
for (const e of ['visibilitychange', 'fullscreenchange']) document.addEventListener(e, stayAwake);

// Full screen is the player's choice, with the button in the header or on the pad. The client asks for it too, at every
// start, when its Window Mode setting (kept in this browser) is not a window.
for (const f of ['requestFullscreen', 'webkitRequestFullscreen']) document.getElementById('game')[f] = async () => {};

// The game's first pictures end the waiting. A graphics card that gives up is told to the player.
if (globalThis.GPUCanvasContext) {
  const next = GPUCanvasContext.prototype.getCurrentTexture;
  let n = 0;
  GPUCanvasContext.prototype.getCurrentTexture = function () {
    if (++n === 3) {
      drawn = true;
      document.getElementById('wait').hidden = true;
      begin();
      stayAwake();
      GPUCanvasContext.prototype.getCurrentTexture = next;
      setTimeout(() => { delete globalThis.vanaFirst; }, 20000);
    }
    return next.call(this);
  };
  const ask = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function (d) {
    const device = await ask.call(this, d);
    card = `${this.info?.vendor ?? ''} ${this.info?.architecture ?? ''}`;
    device.addEventListener('uncapturederror', (e) => graphics(e.error.message));
    device.lost.then((i) => { if (i.reason !== 'destroyed') regain(i.message || 'no reason given'); });
    return device;
  };
}
const trouble = (t) => { last = String(t).slice(0, 300); if (playing && !drawn) say(`The game didn’t start: ${last}`); };
// Ours only: the statistics tags fail too when they are blocked.
const ours = new URL('.', import.meta.url).href;
// Safari gives no file for an error inside the program.
const mine = (e, file) => file?.startsWith(ours) || e instanceof WebAssembly.RuntimeError || !!e?.stack?.includes(ours);
addEventListener('error', (e) => { if (mine(e.error, e.filename)) { trouble(e.message); report(`${e.message} at ${place(e.error)}`); } });
addEventListener('unhandledrejection', (e) => { if (mine(e.reason)) { trouble(e.reason.message); report(`${e.reason.message} at ${place(e.reason)}`); } });
{ const old = console.error; console.error = (...a) => { old(...a); if (/panicked|worker/.test(a[0])) { trouble(a.join(' ')); report(a.join(' ')); } }; }

/** The memory all threads share. A phone may not set aside 4 GB of addresses: it is asked for less, and gets less. */
function room() {
  for (const maximum of phone ? [24576, 16384, 12288] : [65536, 49152, 32768, 24576, 16384]) {
    try { const m = new WebAssembly.Memory({ initial: 384, maximum, shared: true }); limit = maximum; return m; } catch (e) { console.warn(maximum, e); }
  }
  throw new Error('This device doesn’t have enough free memory for the game. Close other apps and tabs and try again.');
}

async function start() {
  if (!globalThis.crossOriginIsolated) throw new Error('This page needs a secure connection (https).');
  if (!navigator.gpu) throw new Error('This browser can’t run the game yet. Please use a current Chrome, Edge or Safari.');
  // Right after the page opened the browser may still be getting its graphics ready.
  let found = await navigator.gpu.requestAdapter();
  for (let n = 0; !found && n < 8; n++) { await new Promise((ok) => setTimeout(ok, 500)); found = await navigator.gpu.requestAdapter(); }
  if (!found) {
    // Chrome on Linux has the API but no graphics card behind it until it is started with Vulkan.
    const linux = /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
    if (linux) {
      document.getElementById('here').textContent = location.origin + location.pathname;
      document.getElementById('linux').hidden = false;
    }
    throw new Error(linux
      ? 'Chrome on Linux can’t use this computer’s graphics card yet. These two steps usually fix it.'
      : 'The browser can’t use this computer’s graphics card. Turn on “Use graphics acceleration when available” in the browser’s settings, restart it and update the graphics driver.');
  }
  tell();
  const [{ text: list, base }, program] = await download();
  compiled = program;
  tell();
  memory = room();
  await init({ module_or_path: compiled, memory });
  vana.web_init();
  // Memory that grows while other threads run is where phones go wrong: a phone gets most of it before they start.
  if (phone) vana.web_room(384);
  for (let i = 0; i < 4; i++) worker();
  const net = new Worker(new URL('./net.js', import.meta.url), { type: 'module' });
  net.onmessage = ({ data }) => { if (data.broke) threadBroke(data.broke); };
  net.postMessage({ compiled, memory });
  const db = await restore();
  await mods.give(vana).catch((e) => console.warn('no mods:', e));
  const save = (last) => { keep(db); kept?.follow(last).catch((e) => console.warn(e)); };
  setInterval(() => { save(false); mods.follow(); session.follow(vana.web_who(), vana.web_playing()); }, 2000);
  addEventListener('pagehide', (e) => { save(true); if (!e.persisted) session.follow(vana.web_who(), false, true); });
  // The server has been silent for a minute (client/lost.rs): the page starts over, with its Play button. Not before it
  // can be loaded again, when it is the player's own internet that is gone.
  globalThis.vanaLost = async () => {
    if (over) return;
    over = true;
    awake?.release().catch(() => {});
    say('The connection to the server was lost.');
    document.getElementById('wait').hidden = false;
    try { sessionStorage.setItem('vana-lost', '1'); } catch { /* only the message is missing then */ }
    save(true);
    await pause(1500);
    for (;;) {
      try { if ((await fetch(location.pathname, { method: 'HEAD', cache: 'no-store' })).ok) break; } catch { /* still offline */ }
      say('The connection to the server was lost. Waiting for your internet to come back…');
      again.hidden = false;
      await pause(4000);
    }
    location.reload();
  };
  // A phone may never come back to a page it put away.
  document.addEventListener('visibilitychange', () => { if (document.hidden) save(true); });
  const look = firstLook();
  if (look) vana.web_phone(look, screen.width, screen.height);
  if (phone) login.start(vana);
  await vana.web_start(base, list, SERVER);
  // The address says a game is on, so the site's statistics can count play apart from visits to this page.
  const here = new URL(location.href);
  here.searchParams.set('gameserver', 'ffxi.online');
  history.replaceState(null, '', here);
  // A closed tab leaves the character standing in the world for a while.
  addEventListener('beforeunload', (e) => { if (!over) e.preventDefault(); });
  document.getElementById('game').focus();
  setTimeout(() => { if (!drawn && playing) { say(`This is taking longer than it should.${last ? ` (${last})` : ''} You can keep waiting or reload this page.`); again.hidden = false; } }, 45000);
}

// The page is opened to play, so the downloads begin at once, but not for someone who saves data. The click starts the
// game, which also lets the page play sound.
if (globalThis.crossOriginIsolated && navigator.gpu && !navigator.connection?.saveData) download().catch(() => {});
try {
  document.getElementById('lost').hidden = !sessionStorage.getItem('vana-lost');
  sessionStorage.removeItem('vana-lost');
} catch { /* no message */ }
const go = document.getElementById('go'), goPad = document.getElementById('gopad');
goPad.hidden = document.getElementById('which').hidden = !touch;
// A phone has no buttons of its own: the on-screen controller comes first there.
if (phone) { goPad.parentNode.prepend(goPad); goPad.focus({ preventScroll: true }); }
const play = (withPad) => {
  document.getElementById('ask').hidden = true;
  go.textContent = 'Play now';
  choose(withPad);
  document.body.className = 'playing';
  scrollTo(0, 0);
  fill();
  playing = true;
  say('Loading the game…');
  start().catch((e) => { console.error(e); say(e.message || String(e)); document.body.className = ''; playing = false; document.getElementById('ask').hidden = false; });
};
go.onclick = () => play(false);
goPad.onclick = () => play(true);
// Pressed before this script was here, when there was only one button.
if (go.dataset.early) play(phone);
