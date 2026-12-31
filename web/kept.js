// A character's own files (macros, equipment sets, map markers, list orders), kept on the server with the character, so
// they are there in every browser and on every device. This browser has a copy, and remembers which version it is.
const API = '/api/play/files';
const RETRY = 15000;
// The files the game makes for a character it has none of. A new browser must not put these over the player's own on the
// server, so they are only sent once the player has changed them.
const UNTOUCHED = new Set(['6012.2889389006', '280.3207533531', '344.2709138207', '28.1260971943', '344.2477199205', '2204.2212974473', '152.92547523', '7624.444951920']);

/** `put(path, bytes)`: a file for the game and this browser. `reread()`: the game reads them again. */
export async function keeper({ who, put, reread }) {
  const mine = new Map(); // path: bytes, as this browser has them
  const db = await new Promise((ok, no) => {
    const r = indexedDB.open('ffxi-online-kept', 1);
    r.onupgradeneeded = () => { r.result.createObjectStore('versions'); r.result.createObjectStore('old'); };
    r.onsuccess = () => ok(r.result);
    r.onerror = () => no(r.error);
  });
  const get = (key) => new Promise((ok, no) => { const q = db.transaction('versions').objectStore('versions').get(key); q.onsuccess = () => ok(q.result); q.onerror = () => no(q.error); });
  const save = (store, value, key) => db.transaction(store, 'readwrite').objectStore(store).put(value, key);

  let on; // the character: { account, code, character, dir, versions: { name: { version, sum } }, here }
  let busy = false, wait = 0;

  const base64 = (b) => { let s = ''; for (let i = 0; i < b.length; i += 8192) s += String.fromCharCode(...b.subarray(i, i + 8192)); return btoa(s); };
  const bytes = (t) => Uint8Array.from(atob(t), (c) => c.charCodeAt(0));
  const sums = new WeakMap();
  const sum = (b) => {
    if (!sums.has(b)) { let h = 5381; for (const x of b) h = (h * 33 ^ x) >>> 0; sums.set(b, `${b.length}.${h}`); }
    return sums.get(b);
  };
  const ask = async (c, more, keepalive = false) => {
    const a = await fetch(API, { method: 'POST', keepalive, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ account: c.account, code: c.code, character: c.character, ...more }) });
    if (!a.ok) throw new Error(`the server said ${a.status}`);
    return a.json();
  };
  /** The files of the character that differ from what the server has: [name, bytes]. */
  const changed = (c) => {
    const out = [];
    for (const [path, b] of mine) {
      const name = path.startsWith(c.dir) ? path.slice(c.dir.length) : '/';
      if (/^[a-z0-9_-]{1,24}\.[a-z0-9]{1,6}$/i.test(name) && b.length <= 65536 && c.versions[name]?.sum !== sum(b) && (c.versions[name] || !UNTOUCHED.has(sum(b)))) out.push([name, b]);
    }
    return out;
  };

  async function fetchAll(c) {
    const { files } = await ask(c, { have: Object.fromEntries(Object.entries(c.versions).map(([n, v]) => [n, v.version])) });
    const dirty = new Map(changed(c));
    let some = false;
    for (const [name, f] of Object.entries(files)) {
      const b = bytes(f.data);
      // Another device wrote it since. What only this browser had is put aside, not lost.
      if (dirty.has(name) && sum(dirty.get(name)) !== sum(b)) save('old', dirty.get(name), `${c.character}/${name}/${Date.now()}`);
      put(c.dir + name, b);
      mine.set(c.dir + name, b);
      c.versions[name] = { version: f.version, sum: sum(b) };
      some = true;
    }
    save('versions', c.versions, c.character);
    c.here = true;
    if (some) reread();
  }

  async function send(c, keepalive) {
    // A page that closes may send 64 KB.
    let room = keepalive ? 45000 : 2e6;
    const files = changed(c).filter(([, b]) => (room -= b.length) > 0);
    if (!files.length) return;
    const { versions } = await ask(c, { files: Object.fromEntries(files.map(([n, b]) => [n, base64(b)])) }, keepalive);
    for (const [name, b] of files) if (versions[name]) c.versions[name] = { version: versions[name], sum: sum(b) };
    save('versions', c.versions, c.character);
  }

  return {
    has: (path, b) => { if (b) mine.set(path, b); else mine.delete(path); },
    async follow(last = false) {
      const [account, code, character, dir] = who().split('\n');
      if (!character) return;
      if (on?.code !== code || on.character !== Number(character)) {
        const before = on;
        if (before?.here) send(before).catch(() => {});
        on = { account: Number(account), code, character: Number(character), dir: `${dir}/`, versions: {}, here: false };
        on.versions = await get(on.character) ?? {};
        wait = 0;
      }
      if (last) return on.here && send(on, true).catch(() => {});
      if (busy || Date.now() < wait) return;
      busy = true;
      const c = on;
      try {
        await (c.here ? send(c) : fetchAll(c));
      } catch (e) {
        console.warn('macros not saved on the server yet:', e.message);
        wait = Date.now() + RETRY;
      }
      busy = false;
    },
  };
}
