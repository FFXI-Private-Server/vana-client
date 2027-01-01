// Keeps the client's sockets (crates/webstd/src/net.rs): a WebSocket to the site's bridge each. Never sleeps, so it
// hears them whatever the other threads wait for.
import init, { web_init, web_net_event, web_net_flag, web_net_next } from './pkg/vana_client.js';
import './broke.js';

const socks = new Map();

function open(id, kind, port) {
  const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/play/net/${kind}/${port}`);
  const s = { ws, before: [] };
  ws.binaryType = 'arraybuffer';
  ws.onopen = () => { s.before.forEach((b) => ws.send(b)); s.before = []; };
  // The bridge says hello (an empty text) once the server answered it.
  ws.onmessage = ({ data }) => (typeof data === 'string' ? web_net_event(id, undefined, false) : web_net_event(id, new Uint8Array(data), false));
  ws.onclose = () => { if (socks.delete(id)) web_net_event(id, undefined, true); };
  socks.set(id, s);
}

function orders() {
  for (let o; (o = web_net_next());) {
    const [id, what, port] = o;
    if (typeof what === 'string') { open(id, what, port); continue; }
    const s = socks.get(id);
    if (!s) continue;
    if (what === undefined) { socks.delete(id); s.ws.close(); }
    else if (s.ws.readyState === 1) s.ws.send(what);
    else s.before.push(what);
  }
}

onmessage = async ({ data: { compiled, memory } }) => {
  await init({ module_or_path: compiled, memory });
  web_init();
  const flag = web_net_flag();
  for (;;) {
    const words = new Int32Array(memory.buffer);
    const seen = Atomics.load(words, flag);
    orders();
    if (Atomics.waitAsync) await Atomics.waitAsync(words, flag, seen, 1000).value;
    else await new Promise((r) => setTimeout(r, 4));
  }
};
