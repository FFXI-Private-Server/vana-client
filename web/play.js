// Starts the browser client: checks the browser, starts the workers its threads run on, loads the file list and the
// kept settings, then hands the canvas over.
import init, * as vana from './pkg/vana_client.js';
import { begin, fill, firstLook } from './touch.js';

const say = (t) => { document.getElementById('say').textContent = t; };
let GAME = 'files';
const SERVER = '64.111.48.22';

// The desktop's graphics API lets a shader sample textures behind any condition; WGSL asks for this to say so.
if (globalThis.GPUDevice) {
  const make = GPUDevice.prototype.createShaderModule;
  GPUDevice.prototype.createShaderModule = function (d) {
    return make.call(this, { ...d, code: `diagnostic(off, derivative_uniformity); ${d.code}` });
  };
}

const free = [], waiting = [];
let compiled, memory;

function worker() {
  const w = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
  w.onmessage = ({ data }) => {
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
const store = () => new Promise((ok, no) => {
  const r = indexedDB.open('ffxi-online', 1);
  r.onupgradeneeded = () => r.result.createObjectStore('files');
  r.onsuccess = () => ok(r.result);
  r.onerror = () => no(r.error);
});

async function restore() {
  try {
    const db = await store();
    const s = db.transaction('files').objectStore('files');
    const all = (q) => new Promise((ok, no) => { q.onsuccess = () => ok(q.result); q.onerror = () => no(q.error); });
    const [keys, values] = await Promise.all([all(s.getAllKeys()), all(s.getAll())]);
    keys.forEach((k, i) => vana.web_put(k, values[i]));
    return db;
  } catch (e) {
    console.warn('settings are not kept in this browser:', e);
  }
}

function keep(db) {
  const changed = vana.web_changed();
  if (!db || !changed.length) return;
  const s = db.transaction('files', 'readwrite').objectStore('files');
  for (const [path, bytes] of changed) if (bytes) s.put(bytes, path); else s.delete(path);
}

/** A step that goes over the network: three tries, and the message says which it was. */
async function tries(what, f) {
  for (let n = 1; ; n++) {
    try { return await f(); } catch (e) {
      if (n === 3) throw new Error(`${what} (${e.message || e})`);
      console.warn(what, e);
      say('The connection dropped. Trying again…');
      await new Promise((ok) => setTimeout(ok, n * 1500));
    }
  }
}

/** The memory all threads share. A phone may not set aside 4 GB of addresses: it is asked for less until it agrees. */
function room() {
  for (const maximum of [65536, 49152, 32768, 24576, 16384]) {
    try { return new WebAssembly.Memory({ initial: 260, maximum, shared: true }); } catch (e) { console.warn(maximum, e); }
  }
  throw new Error('This device doesn’t have enough free memory for the game. Close other apps and tabs and try again.');
}

async function start() {
  if (!globalThis.crossOriginIsolated) throw new Error('This page needs a secure connection (https).');
  if (!navigator.gpu) throw new Error('This browser can’t run the game yet. Please use a current Chrome, Edge or Safari.');
  const [answer, list] = await tries('The list of the game’s files didn’t load.', async () => {
    const a = await fetch(`${GAME}/manifest.txt`, { cache: 'no-cache' });
    return [a, await a.text()];
  });
  if (!answer.ok) throw new Error('The game’s files are being updated. Please try again in a few minutes.');
  // The files are kept by the browser under this version's address, so an update is never mixed with older ones.
  GAME += `/v${Math.floor(Date.parse(answer.headers.get('last-modified')) / 1000) || 0}`;
  if (!await navigator.gpu.requestAdapter()) {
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
  say('Loading the game… the first time takes a little longer.');
  compiled = await tries('The game program didn’t load.', () => WebAssembly.compileStreaming(fetch(new URL('./pkg/vana_client_bg.wasm', import.meta.url))));
  memory = room();
  await init({ module_or_path: compiled, memory });
  vana.web_init();
  for (let i = 0; i < 4; i++) worker();
  new Worker(new URL('./net.js', import.meta.url), { type: 'module' }).postMessage({ compiled, memory });
  const db = await restore();
  setInterval(() => keep(db), 2000);
  addEventListener('pagehide', () => keep(db));
  const look = firstLook();
  if (look) vana.web_phone(look, screen.width, screen.height);
  await vana.web_start(new URL(GAME, location.href).href, list, SERVER);
  // The address says a game is on, so the site's statistics can count play apart from visits to this page.
  const here = new URL(location.href);
  here.searchParams.set('gameserver', 'ffxi.online');
  history.replaceState(null, '', here);
  // A closed tab leaves the character standing in the world for a while.
  addEventListener('beforeunload', (e) => e.preventDefault());
  document.getElementById('wait').hidden = true;
  document.getElementById('game').focus();
  begin();
}

// Nothing is fetched before the player has read what this is. The click also lets the page play sound.
document.getElementById('go').onclick = () => {
  document.getElementById('ask').hidden = true;
  document.body.className = 'playing';
  scrollTo(0, 0);
  fill();
  say('Loading the game…');
  start().catch((e) => { console.error(e); say(e.message || String(e)); document.body.className = ''; });
};
