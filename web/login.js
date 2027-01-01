// A phone's log-in form, over the whole screen in place of the game's small one: real fields, so a tap brings up the
// keyboard and the phone offers its saved password. The on-screen controller comes once the player is in.
const root = document.documentElement, form = document.getElementById('login'), canvas = document.getElementById('game');
const { account, password, code, remember } = form.elements;
const say = form.querySelector('[role=alert]'), go = form.querySelector('[type=submit]'), more = form.querySelector('details');
/** The game's words without its error numbers. */
const plain = (e) => {
  if (e.includes('invalid username')) return `That username and password don’t match.${more.open ? ' Or the one-time code is wrong: enter the newest one.' : ''}`;
  const s = e.replace(/ \((FFXI-\d+|code 0x\w+)\)$/, '');
  return s.charAt(0).toUpperCase() + s.slice(1);
};
let shown = false, given = false;

export function start(vana) {
  root.classList.add('logging');
  vana.web_form(true);
  const show = (on) => {
    shown = on;
    form.hidden = !on;
    root.classList.toggle('logging', on);
    if (on) return;
    document.activeElement?.blur();
    canvas.focus({ preventScroll: true });
    // The game itself is played sideways; the form is easier to fill in upright.
    screen.orientation?.lock?.('landscape').catch(() => {});
  };
  // The game would take the keys as its own.
  for (const t of ['keydown', 'keyup', 'keypress']) form.addEventListener(t, (e) => e.stopPropagation());
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    if (!account.value.trim()) return account.focus();
    if (!password.value && !password.dataset.saved) return password.focus();
    say.textContent = '';
    vana.web_login(account.value.trim(), password.value, code.value.replace(/\s/g, ''), remember.checked);
    document.activeElement?.blur();
  });
  form.querySelector('#eye').addEventListener('click', (e) => {
    const see = password.type === 'password';
    password.type = see ? 'text' : 'password';
    e.currentTarget.textContent = see ? 'Hide' : 'Show';
  });
  let before = '';
  const timer = setInterval(() => {
    const now = vana.web_login_screen();
    if (now === undefined) { if (shown) { password.value = code.value = ''; show(false); } before = ''; return; }
    if (now === before) return;
    before = now;
    const s = JSON.parse(now);
    if (!given) { given = true; account.value ||= s.name; remember.checked = s.remember; }
    if (s.saved && !password.value) { password.dataset.saved = '1'; password.placeholder = 'Saved on this phone'; }
    if (!s.saved) { delete password.dataset.saved; password.placeholder = ''; }
    go.disabled = s.busy;
    go.textContent = s.busy ? 'Logging in…' : 'Log in';
    say.textContent = plain(s.error);
    if (/trust token/.test(s.error)) more.open = true;
    if (!shown) { given = true; show(true); }
  }, 150);
  form.querySelector('#own').addEventListener('click', () => { clearInterval(timer); vana.web_form(false); show(false); });
}
