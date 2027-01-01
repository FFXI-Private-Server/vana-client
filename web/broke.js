// For the client's threads (worker.js, net.js): what goes wrong in one is told to the page, which has the report a phone
// can show (play.js). Without it only the main thread's own stop was seen, a moment later and somewhere else.
export const broke = (e) => postMessage({ broke: { message: String(e?.message ?? e), stack: String(e?.stack ?? '') } });
// The program says here why it gave up, before it does.
const old = console.error;
console.error = (...a) => { old(...a); broke({ message: a.join(' ') }); };
addEventListener('unhandledrejection', (e) => broke(e.reason));
