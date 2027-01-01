// Who plays here is logged in to the website too, for as long as they play (app/api/play/session there). A login the
// player made on the website themselves is left alone.
const KEEP = 600000;
let on, turn = Promise.resolve();
const ask = async (c, what) => {
  const a = await fetch('/api/play/session', { method: 'POST', keepalive: true, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ account: c.account, code: c.code, do: what }) });
  if (!a.ok) throw new Error(`the site said ${a.status}`);
  return a.json();
};
const end = (c) => { if (c?.ours) ask(c, 'end').catch((e) => console.warn('website:', e.message)); };

/** Every two seconds, and once more when the page goes (`last`). `who`: the client's web_who, `playing`: its web_playing. */
export function follow(who, playing, last = false) {
  const [account, code] = who.split('\n');
  if (last || !playing || (on && on.code !== code)) {
    const was = on;
    on = undefined;
    // The page that goes can't wait for an answer.
    if (last) end(was); else if (was) turn = turn.then(() => end(was));
    if (last || !playing) return;
  }
  on ??= { account: Number(account), code, ours: false, tries: 0, next: 0 };
  const c = on, now = Date.now();
  if (now < c.next) return;
  if (c.ours) { c.next = now + KEEP; ask(c, 'keep').catch((e) => { console.warn('website:', e.message); c.next = Date.now() + 30000; }); return; }
  if (c.tries === 5) return;
  c.tries++;
  c.next = now + 5000;
  turn = turn.then(async () => {
    try {
      c.ours = (await ask(c, 'start')).ours;
      c.tries = 5;
      c.next = Date.now() + KEEP;
      if (on !== c) end(c); // left in the meantime
    } catch (e) { console.warn('not logged in to the website:', e.message); }
  });
}
