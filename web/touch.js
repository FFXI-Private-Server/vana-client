// Touch screens: a tap as a click, a drag as the camera, two fingers as the wheel. On phones and tablets also the
// phone's own keyboard. Who picks "Play with on-screen controller" gets a gamepad on the screen, which the client reads
// as a real one. Handhelds such as the ROG Ally have a touch screen too, but real buttons: they are no phones.
// `?touch=1` makes any device a phone, `?touch=0` one without a touch screen.
const asked = new URL(location.href).searchParams.get('touch');
const agent = navigator.userAgent, points = navigator.maxTouchPoints;
// An iPad says it is a Mac, and no Mac has a touch screen.
export const phone = asked ? asked === '1' : points > 0 && (/Android|iPhone|iPad|iPod/.test(agent) || (/Macintosh/.test(agent) && points > 1));
export const touch = asked ? asked === '1' : points > 0;
/** The gamepad on the screen was picked. */
let screenPad = false;
export function choose(on) {
  screenPad = on;
  if (on) document.documentElement.classList.add('phone');
}

/** The size the client's own windows get, in percent (its Interface Size): text a finger's width can hit. */
let look = 0;
const canvas = document.getElementById('game');

if (phone) {
  document.documentElement.classList.add('phone');
  // Three pixels to a point is more than a phone's GPU should draw. winit takes the canvas's size from this number
  // once it can't ask for the screen's own pixels.
  const ratio = Math.min(devicePixelRatio, 2);
  Object.defineProperty(window, 'devicePixelRatio', { get: () => ratio, configurable: true });
  if (globalThis.ResizeObserverEntry) delete ResizeObserverEntry.prototype.devicePixelContentBoxSize;
  look = Math.round(Math.min(150, Math.max(50, 0.55 * 1080 / (Math.min(screen.width, screen.height) * ratio) * 100)) / 5) * 5;
  // There is no pointer to lock; the drags below carry their own movement.
  canvas.requestPointerLock = () => Promise.resolve();
  document.exitPointerLock = () => {};
}

/** Before the client starts: the Interface Size for a phone's first visit, or 0. */
export function firstLook() {
  if (!phone) return 0;
  try {
    if (localStorage.getItem('phone-look')) return 0;
    localStorage.setItem('phone-look', '1');
  } catch {}
  return look;
}

/** From the Play button's click: the whole screen, sideways. iPhones have neither. */
export async function fill(asked = false) {
  if (!phone && !asked) return;
  try {
    await document.documentElement.requestFullscreen({ navigationUI: 'hide' });
    // Not while the log-in form is up (login.js), which locks it afterwards.
    if (asked) await screen.orientation.lock('landscape');
  } catch {}
}

// ---- The gamepad: standard layout. The client plays with one pad, the first it finds, so a real one is part of this
// one instead of standing beside it, and both work.
const B = { a: 0, b: 1, x: 2, y: 3, lb: 4, rb: 5, lt: 6, rt: 7, l3: 10, r3: 11, up: 12, down: 13, left: 14, right: 15 };
const pad = {
  id: 'On-screen gamepad', index: 90, connected: true, mapping: 'standard', timestamp: 0, axes: [0, 0, 0, 0],
  buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
};
const mine = pad.buttons.map(() => 0), stickAt = [0, 0];
function together(real) {
  const found = real.filter((p) => p?.connected && p.mapping === 'standard');
  pad.buttons.forEach((b, i) => {
    b.value = Math.max(mine[i], ...found.map((p) => p.buttons[i]?.value ?? 0));
    b.pressed = !!mine[i] || found.some((p) => p.buttons[i]?.pressed);
    b.touched = b.pressed;
  });
  const far = (i) => [stickAt[i] ?? 0, ...found.map((p) => p.axes[i] ?? 0)].reduce((a, b) => (Math.abs(b) > Math.abs(a) ? b : a));
  pad.axes = [0, 1, 2, 3].map(far);
  pad.timestamp = performance.now();
  return [pad, ...real.filter((p) => p && p.mapping !== 'standard')];
}
const press = (name, on) => { mine[B[name]] = +on; };

// ---- Keys and the mouse, as the canvas would get them.
const CODES = { ' ': 'Space', '/': 'Slash', '-': 'Minus', '=': 'Equal', ',': 'Comma', '.': 'Period', ';': 'Semicolon', "'": 'Quote', '[': 'BracketLeft', ']': 'BracketRight', '\\': 'Backslash', '`': 'Backquote' };
function key(k) {
  const code = CODES[k] ?? (/^[a-z]$/i.test(k) ? `Key${k.toUpperCase()}` : /^\d$/.test(k) ? `Digit${k}` : k.length > 1 ? k : '');
  const e = { key: k, code, bubbles: true, cancelable: true };
  canvas.dispatchEvent(new KeyboardEvent('keydown', e));
  setTimeout(() => canvas.dispatchEvent(new KeyboardEvent('keyup', e)), 50);
}

function mouse(type, x, y, button = -1, buttons = 0, dx = 0, dy = 0) {
  const e = new PointerEvent(type, { bubbles: true, cancelable: true, pointerType: 'mouse', pointerId: 1, isPrimary: true, clientX: x, clientY: y, button, buttons, movementX: dx, movementY: dy });
  // winit reads the moves out of this list, which is empty for an event made here.
  Object.defineProperties(e, { getCoalescedEvents: { value: () => [e] }, movementX: { value: dx }, movementY: { value: dy } });
  canvas.dispatchEvent(e);
}

let typing = false;
const field = document.getElementById('type');

export function begin() {
  if (touch) fingersOn();
  if (phone || screenPad) padOn();
}

function padOn() {
  const ui = document.getElementById('pad');
  ui.hidden = false;
  const real = navigator.getGamepads.bind(navigator);
  navigator.getGamepads = () => together([...real()]);
  // Without the on-screen controller only the bar is there. Its Pad button shows and hides the rest, and so does
  // the first press on a real controller.
  ui.classList.toggle('off', !screenPad);
  addEventListener('gamepadconnected', () => ui.classList.add('off'));

  // ---- The phone's keyboard, through a field nobody sees. What is in the field is compared with what was, because
  // phone keyboards change whole words at once.
  const FULL = '........';
  let was = FULL;
  const reset = () => { field.value = was = FULL; field.setSelectionRange(FULL.length, FULL.length); };
  const inside = () => document.activeElement === field;
  const type = (on) => { typing = on; if (on) { reset(); field.focus({ preventScroll: true }); } else canvas.focus({ preventScroll: true }); };
  // The client drops its keys and pad when the canvas loses the focus; the field taking it doesn't count.
  for (const t of ['blur', 'focus']) addEventListener(t, (e) => { if (e.target === canvas && e.relatedTarget === field) e.stopImmediatePropagation(); }, true);
  field.addEventListener('input', (e) => {
    const now = field.value;
    let same = 0;
    while (same < was.length && same < now.length && was[same] === now[same]) same++;
    for (let i = same; i < was.length; i++) key('Backspace');
    for (const c of now.slice(same)) key(c);
    was = now;
    if (!e.isComposing && (now.length < 4 || now.length > 60)) reset();
  });
  field.addEventListener('keydown', (e) => { e.stopPropagation(); if (e.key === 'Enter') { e.preventDefault(); key('Enter'); type(false); } });
  field.addEventListener('blur', () => { typing = false; ui.classList.remove('typing'); shift(); });
  field.addEventListener('focus', () => ui.classList.add('typing'));
  // The keyboard covers the bottom, where the chat line is: the picture moves up by as much.
  const view = window.visualViewport;
  const shift = () => { canvas.style.transform = inside() && view ? `translateY(${Math.min(0, view.height + view.offsetTop - innerHeight)}px)` : ''; };
  view?.addEventListener('resize', shift);
  stickAndButtons(ui, type);
}

// ---- Fingers on the picture.
function fingersOn() {
  const fingers = new Map();
  // The client holds the pointer for a camera drag. A finger isn't one, and its drags carry their own movement.
  const lock = canvas.requestPointerLock;
  canvas.requestPointerLock = function (...a) { return fingers.size ? Promise.resolve() : lock.apply(this, a); };
  let drag = false, wheel = 0, two = false;
  const take = (e) => { if (e.pointerType !== 'touch' || !e.isTrusted) return false; e.preventDefault(); e.stopImmediatePropagation(); return true; };
  const spread = () => { const [p, q] = [...fingers.values()]; return Math.hypot(p.x - q.x, p.y - q.y); };
  const on = (type, f) => canvas.addEventListener(type, (e) => { if (take(e)) f(e); }, { capture: true, passive: false });
  on('pointerdown', (e) => {
    try { canvas.setPointerCapture(e.pointerId); } catch {}
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY, x0: e.clientX, y0: e.clientY });
    if (fingers.size === 1) { two = false; mouse('pointermove', e.clientX, e.clientY); }
    else if (fingers.size === 2) { two = true; wheel = 0; if (drag) { const [p] = fingers.values(); mouse('pointerup', p.x, p.y, 2); drag = false; } }
  });
  on('pointermove', (e) => {
    const f = fingers.get(e.pointerId);
    if (!f) return;
    const before = fingers.size === 2 ? spread() : 0, dx = e.clientX - f.x, dy = e.clientY - f.y;
    if (fingers.size === 1 && !two && !drag && Math.hypot(e.clientX - f.x0, e.clientY - f.y0) > 9) { drag = true; mouse('pointerdown', f.x0, f.y0, 2, 2); }
    f.x = e.clientX; f.y = e.clientY;
    if (drag) mouse('pointermove', f.x, f.y, -1, 2, dx, dy);
    else if (fingers.size === 2) {
      // Both up or down scrolls a list; apart or together is the wheel too, which zooms.
      wheel += dy / 2 + (spread() - before);
      while (Math.abs(wheel) >= 12) {
        const s = Math.sign(wheel);
        wheel -= s * 12;
        canvas.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, deltaMode: 1, deltaY: -s, clientX: f.x, clientY: f.y }));
      }
    }
  });
  const lift = (e, tap) => {
    const f = fingers.get(e.pointerId);
    if (!fingers.delete(e.pointerId) || !f) return;
    if (drag && !fingers.size) { mouse('pointerup', f.x, f.y, 2); drag = false; }
    else if (tap && !two && !drag) {
      const keep = typing;
      // A frame between them: the client looks at what is under the pointer once a frame.
      setTimeout(() => { mouse('pointerdown', f.x, f.y, 0, 1); if (keep) field.focus({ preventScroll: true }); }, 40);
      setTimeout(() => mouse('pointerup', f.x, f.y, 0), 110);
    }
  };
  on('pointerup', (e) => lift(e, true));
  on('pointercancel', (e) => lift(e, false));
  for (const t of ['pointerover', 'pointerout', 'pointerenter', 'pointerleave']) on(t, () => {});
  canvas.addEventListener('contextmenu', (e) => e.preventDefault());
}

function stickAndButtons(ui, type) {
  // ---- The stick.
  const stick = document.getElementById('stick'), knob = stick.firstElementChild;
  let held = null;
  const steer = (e) => {
    const r = stick.getBoundingClientRect(), R = r.width / 2, x = (e.clientX - r.left - R) / (R * .72), y = (e.clientY - r.top - R) / (R * .72), l = Math.max(1, Math.hypot(x, y));
    stickAt[0] = x / l; stickAt[1] = y / l;
    knob.style.transform = `translate(${x / l * R * .5}px, ${y / l * R * .5}px)`;
  };
  const let_go = (e) => { if (e.pointerId !== held) return; held = null; stickAt[0] = stickAt[1] = 0; knob.style.transform = ''; };
  stick.addEventListener('pointerdown', (e) => { e.preventDefault(); held = e.pointerId; try { stick.setPointerCapture(held); } catch {} steer(e); });
  stick.addEventListener('pointermove', (e) => { if (e.pointerId === held) steer(e); });
  stick.addEventListener('pointerup', let_go);
  stick.addEventListener('pointercancel', let_go);

  // ---- The buttons.
  for (const b of ui.querySelectorAll('[data-b]')) {
    const set = (on) => { b.classList.toggle('on', on); press(b.dataset.b, on); };
    b.addEventListener('pointerdown', (e) => { e.preventDefault(); try { b.setPointerCapture(e.pointerId); } catch {} set(true); navigator.vibrate?.(8); });
    // A quick tap still lasts a few of the client's frames.
    const off = () => setTimeout(() => set(false), 60);
    b.addEventListener('pointerup', off);
    b.addEventListener('pointercancel', off);
  }
  const acts = {
    keys: () => type(!typing),
    chat: () => { if (!typing) key(' '); type(true); },
    pad: () => ui.classList.toggle('off'),
    site: () => document.documentElement.classList.toggle('site'),
    full: () => (document.fullscreenElement ? document.exitFullscreen() : fill(true)),
  };
  for (const b of ui.querySelectorAll('[data-do]')) {
    b.addEventListener('pointerdown', (e) => e.preventDefault());
    // The focus must move inside the click, or the phone keeps its keyboard down.
    b.addEventListener('click', () => acts[b.dataset.do]());
    b.addEventListener('mousedown', (e) => e.preventDefault());
  }
  if (!document.documentElement.requestFullscreen) ui.querySelector('[data-do=full]').hidden = true;
}
