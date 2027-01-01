// The mods of the page's Options menu (they come with the client: mods.py). Each: folder in assets/mods, name, what it
// does, and the settings that make it show something when it is switched on (none: it only has to run).
import { phone } from './touch.js';

const on = ['on'];
const EVERY = [
  ['Popular', [
    ['minimap', 'Minimap', 'A small map in a corner that follows you and shows what is near.', on],
    ['timers', 'Timers', 'Recasts, your effects and the ones you put on others.', on],
    ['target-info', 'Target Info', 'Your target’s distance and HP percent.', ['distance', 'hpp']],
    ['skillchain', 'Skillchain Helper', 'Which skillchains your party can make, and when to magic burst.', on],
    ['dps', 'Damage Meter', 'Your party’s damage and each member’s share. /dps reset starts again.', ['window']],
    ['xp-tracker', 'XP Tracker', 'Your experience and how much you get in an hour.', on],
    ['regime', 'Training Regime', 'The Fields of Valor page you took and your kills.', on],
    ['equipment-grid', 'Equipment Grid', 'What you wear, as icons, with your ammunition.', on],
    ['find', 'Find', '/find and an item’s name: which bag has it, on all your characters.', []],
    ['timestamps', 'Timestamps', 'The time on every chat line.', on],
    ['chat-alerts', 'Chat Alerts', 'A sound for tells, invites and when someone says your name.', on],
    ['hotbar', 'Hotbars', 'Bars of actions with icons and recasts. //hb sets them up.', on],
  ]],
  ['Map', [
    ['exit-markers', 'Exit Markers', 'Shows on the ground where a zone ends.', on],
  ]],
  ['Fighting', [
    ['target-bar', 'Target Bar', 'A large HP bar for your target, with what it is casting.', on],
    ['target-debuffs', 'Target Debuffs', 'The effects on your target.', on],
    ['player-bars', 'Player Bars', 'Your HP, MP and TP as bars.', on],
    ['swing-timer', 'Swing Timer', 'When your next attack comes.', on],
    ['range-rings', 'Range Rings', 'Rings around you, such as how far your songs reach.', on],
    ['target-marker', 'Target Marker', 'A ring on the ground under your target.', on],
  ]],
  ['Progress and items', [
    ['skill-log', 'Skill-up Log', 'What you gained this session, your skills and their caps.', on],
    ['loot-tracker', 'Loot Tracker', 'What each kind of monster dropped this session.', on],
    ['gathering-log', 'Gathering Log', 'What you mined, logged, harvested and dug up, and how often it worked.', on],
    ['inventory-hud', 'Inventory', 'Bag space, gil and items you choose: //bags add and the name.', on],
    ['instant-ah', 'InstantAH', 'A bid at the auction house shows its result at once.', on],
    ['gear-stats', 'Gear Stats', '/gearstats: what your gear adds up to.', on],
  ]],
  ['Chat', [
    ['chat-filter', 'Chat Filter', 'Hides repeated lines. Shouts, yells and words are in its settings.', on],
    ['chat-windows', 'Chat Windows', 'A window for one channel: //chatwin tell, party, ls…', on],
    ['battle-text', 'Battle Text', 'Shorter battle lines with coloured names.', ['ready', 'short', 'names']],
  ]],
  ['Jobs', [
    ['pet-status', 'Pet Status', 'Your pet’s HP, MP, TP and what it is fighting.', on],
    ['job-gauges', 'Job Gauges', 'What your job counts, such as stratagems, shadows and maneuvers.', on],
    ['roll-helper', 'Roll Helper', 'Corsair: your roll’s number, whether it is lucky, and its power.', on],
    ['blue-sets', 'Blue Magic Sets', 'Keep and change sets of blue magic: //blu.', on],
    ['automaton-sets', 'Automaton Sets', 'Keep and change your automaton’s parts: //automaton.', on],
  ]],
  ['Controls', [
    ['pad-bars', 'Pad Bars', 'Controller: hold LT or RT for eight actions each. Not together with Hotbars.', on],
    ['quick-commands', 'Quick Commands', 'Type a spell as a command, like /cure3 me.', on],
    ['cast-grid', 'Cast Grid', 'Buttons at the party list that cast on that member.', on],
  ]],
  ['Looks', [
    ['clock', 'Clock', 'Your own time and the moon next to the game’s clock.', on],
    ['cutscene-speed', 'Cutscene Speed', 'Plays cutscenes faster.', on],
    ['camera-range', 'Camera Range', 'How far away the camera stays. Set the distance in its settings.', on],
    ['visual-tweaks', 'Visual Tweaks', 'Brightness, colours and drawn looks. Choose them in its settings.', on],
  ]],
];

/** Whose add-ons gave the ideas (docs/extras-as-mods.md), by the author each one's own file names. Ours are new code. */
const THANKS = {
  'instant-ah': 'InstantAH by atom0s (Ashita)',
  minimap: 'minimapmon by atom0s (Ashita)',
  timers: 'recast by atom0s, Thorny and RZN (Ashita)',
  'target-info': 'TargetInfo by Arcon (Windower)',
  dps: 'Scoreboard by Suji (Windower)',
  'xp-tracker': 'PointWatch by Byrth (Windower)',
  'equipment-grid': 'EquipViewer by Tako and Rubenator (Windower), equipmon by atom0s (Ashita)',
  find: 'FindAll by Zohno (Windower)',
  timestamps: 'Timestamp by Zohno (Windower), timestamp by atom0s (Ashita)',
  'target-bar': 'EnemyBar by mmckee (Windower)',
  'target-debuffs': 'Debuffed by Xathe (Windower)',
  'player-bars': 'XIVBar by Edeon (Windower)',
  'range-rings': 'DistancePlus by Sammeh (Windower)',
  'inventory-hud': 'InvTracker and GilTracker by sylandro (Windower)',
  'battle-text': 'BattleMod by Byrth, SnickySnacks and Kenshi (Windower)',
  'pet-status': 'PetTP by SnickySnacks (Windower), petinfo by atom0s and Tornac (Ashita)',
  'roll-helper': 'RollTracker by Balloon (Windower)',
  'blue-sets': 'AzureSets by Nitrous (Windower)',
  'automaton-sets': 'AutoControl by Nitrous (Windower)',
  'quick-commands': 'Shortcuts by Byrth (Windower)',
  clock: 'Clock by StarHawk (Windower), clock by atom0s (Ashita)',
};

/** On a computer always on, so not in the menu. mods.py reads this line. */
const FIXED = ['dialogue-bubbles', 'map-overlay', 'map-notes', 'zone-banner'];
/** A phone has room and buttons for few: these are always on, those can be chosen, and the rest is not there at all. */
const ALWAYS = phone ? ['timestamps', 'zone-banner'] : FIXED;
const CHOICE = ['chat-alerts', 'target-info', 'instant-ah'];
/** On the first time a character plays; the player can switch them off. */
const FIRST = phone ? ['instant-ah'] : ['dps', 'battle-text', 'instant-ah'];
const MODS = phone ? [['Mods', EVERY.flatMap(([, l]) => l).filter(([id]) => CHOICE.includes(id))]] : EVERY;
const KEY = 'ffxi-mods', MET = 'ffxi-mods-met';
const all = new Map(MODS.flatMap(([, l]) => l.map((m) => [m[0], m])));
/** on: the mods that are on. todo: switched here, not yet told to the game. */
const read = () => { try { const s = JSON.parse(localStorage[KEY]); const mine = (l) => new Set((l ?? []).filter((id) => !ALWAYS.includes(id))); return { on: mine(s.on), todo: mine(s.todo) }; } catch { return { on: new Set(), todo: new Set() }; } };
const state = read();
const write = () => { try { localStorage[KEY] = JSON.stringify({ on: [...state.on], todo: [...state.todo] }); } catch { /* not kept in this browser */ } };

let vana;
/** What the game was told and has not done yet: it switches mods once the character is in the world. */
const sent = new Map();
const boxes = new Map();
const show = () => {
  for (const [id, b] of boxes) b.checked = state.on.has(id);
  const n = [...state.on].filter((id) => all.has(id)).length;
  document.querySelector('#options summary').textContent = n ? `Options (${n})` : 'Options';
};
function tell() {
  if (!vana) return;
  for (const id of state.todo) if (sent.get(id) !== state.on.has(id)) { sent.set(id, state.on.has(id)); vana.web_mod(id, state.on.has(id), all.get(id)?.[3] ?? []); }
}
function turn(id, yes) {
  if (yes) state.on.add(id); else state.on.delete(id);
  state.todo.add(id);
  write();
  tell();
  show();
}

/** The menu in the page's header. */
export function menu() {
  const to = document.querySelector('#options > div');
  const make = (tag, text, parent) => { const e = document.createElement(tag); e.textContent = text; parent.append(e); return e; };
  make('p', 'Add-ons for the game. They switch on and off while you play. More settings are in the game: Menu, Mods.', to);
  make('p', 'Each character has its own. What you pick before logging in is for the character you log in with.', to).id = 'whose';
  for (const [name, list] of MODS) {
    const set = document.createElement('fieldset');
    make('legend', name, set);
    for (const [id, title, text] of list) {
      const row = make('label', '', set), box = document.createElement('input');
      box.type = 'checkbox';
      box.addEventListener('change', () => turn(id, box.checked));
      row.append(box);
      const words = make('span', '', row);
      make('b', title, words);
      make('small', text, words);
      boxes.set(id, box);
    }
    to.append(set);
  }
  const off = make('button', 'Turn all off', to);
  off.type = 'button';
  off.addEventListener('click', () => { for (const id of [...state.on]) if (all.has(id)) turn(id, false); });
  const thanks = make('details', '', to);
  make('summary', 'Credits', thanks);
  make('p', 'These add-ons are new code for this client, which is built on vana-client by Lenon Kitchens. Many follow the ideas of add-ons that players made for Windower and Ashita over the years. Thank you to their authors, and to the others not named here:', thanks);
  const names = make('ul', '', thanks);
  for (const [id, who] of Object.entries(THANKS)) if (all.has(id)) make('li', `${all.get(id)[1]}: after ${who}`, names);
  show();
  document.getElementById('options').hidden = false;
}

/** The game has started: the mods' files, then the switches. */
export async function give(program) {
  const a = await fetch(new URL('./pkg/mods.json', import.meta.url));
  if (!a.ok) throw new Error(`mods: ${a.status}`);
  let files = await a.text();
  if (phone) files = JSON.stringify(Object.fromEntries(Object.entries(JSON.parse(files)).filter(([f]) => [...ALWAYS, ...CHOICE].includes(f.split('/')[0]))));
  program.web_mods(files, ALWAYS);
  vana = program;
  tell();
}

/** The game's own Mods window switches them too. */
export function follow() {
  const now = vana?.web_mods_on()?.filter((id) => !ALWAYS.includes(id));
  if (!now) return;
  const name = now.shift(), who = `These are ${name}’s. Each character has its own.`, line = document.getElementById('whose');
  if (line.textContent !== who) line.textContent = who;
  try {
    const met = JSON.parse(localStorage[MET] ?? '[]');
    for (const id of FIRST) {
      if (met.includes(`${name} ${id}`)) continue;
      met.push(`${name} ${id}`);
      localStorage[MET] = JSON.stringify(met);
      if (!now.includes(id) && !state.todo.has(id)) turn(id, true);
    }
  } catch { /* nothing is kept in this browser: then not by itself */ }
  const before = state.todo.size;
  for (const id of state.todo) if (sent.has(id) && now.includes(id) === state.on.has(id)) { state.todo.delete(id); sent.delete(id); }
  if (before !== state.todo.size) write();
  if (state.todo.size || (now.length === state.on.size && now.every((id) => state.on.has(id)))) return;
  state.on = new Set(now);
  write();
  show();
}
