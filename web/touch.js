// Phones and tablets: an on-screen gamepad the client reads as a real one, a tap as a click, a drag as the camera,
// two fingers as the wheel, and the phone's own keyboard. `?touch=1` turns it on anywhere, `?touch=0` off.
const asked = new URL(location.href).searchParams.get('touch');
export const phone = asked ? asked === '1' : matchMedia('(pointer: coarse)').matches && navigator.maxTouchPoints > 0;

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
export async function fill() {
  if (!phone) return;
  try {
    await document.documentElement.requestFullscreen({ navigationUI: 'hide' });
    await screen.orientation.lock('landscape');
  } catch {}
}

// ---- The gamepad: standard layout, seen by navigator.getGamepads beside any real one.
const B = { a: 0, b: 1, x: 2, y: 3, lb: 4, rb: 5, lt: 6, rt: 7, l3: 10, r3: 11, up: 12, down: 13, left: 14, right: 15 };
const pad = {
  id: 'On-screen gamepad', index: 90, connected: true, mapping: 'standard', timestamp: 0, axes: [0, 0, 0, 0],
  buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
};
const press = (name, on) => { const b = pad.buttons[B[name]]; b.pressed = b.touched = on; b.value = +on; pad.timestamp = performance.now(); };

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

export function begin() {
  if (!phone) return;
  const ui = document.getElementById('pad');
  ui.hidden = false;
  const real = navigator.getGamepads.bind(navigator);
  navigator.getGamepads = () => [...real(), pad];
  // A real controller needs no picture of one.
  const see = () => ui.classList.toggle('bare', [...real()].some(Boolean));
  addEventListener('gamepadconnected', see);
  addEventListener('gamepaddisconnected', see);
  see();

  // ---- The phone's keyboard, through a field nobody sees. What is in the field is compared with what was, because
  // phone keyboards change whole words at once.
  const field = document.getElementById('type'), FULL = '........';
  let was = FULL, typing = false;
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

  // ---- Fingers on the picture.
  const fingers = new Map();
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

  // ---- The stick.
  const stick = document.getElementById('stick'), knob = stick.firstElementChild;
  let held = null;
  const steer = (e) => {
    const r = stick.getBoundingClientRect(), R = r.width / 2, x = (e.clientX - r.left - R) / (R * .72), y = (e.clientY - r.top - R) / (R * .72), l = Math.max(1, Math.hypot(x, y));
    pad.axes[0] = x / l; pad.axes[1] = y / l;
    knob.style.transform = `translate(${x / l * R * .5}px, ${y / l * R * .5}px)`;
  };
  const let_go = (e) => { if (e.pointerId !== held) return; held = null; pad.axes[0] = pad.axes[1] = 0; knob.style.transform = ''; };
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
    full: () => (document.fullscreenElement ? document.exitFullscreen() : fill()),
  };
  for (const b of ui.querySelectorAll('[data-do]')) {
    b.addEventListener('pointerdown', (e) => e.preventDefault());
    // The focus must move inside the click, or the phone keeps its keyboard down.
    b.addEventListener('click', () => acts[b.dataset.do]());
    b.addEventListener('mousedown', (e) => e.preventDefault());
  }
  if (!document.documentElement.requestFullscreen) ui.querySelector('[data-do=full]').hidden = true;
}
