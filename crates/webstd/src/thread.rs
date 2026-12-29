//! Threads as web workers. The page starts the workers (web/play.js) and each runs one job at a time; a new thread is
//! a job handed to a free one.

use crate::sync::{Arc, Condvar, Mutex};
use std::io;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
pub use std::thread::{AccessError, LocalKey, Result, Thread, ThreadId, current, panicking};
use std::time::Duration;

type Job = Box<dyn FnOnce() + Send>;

/// Runs a job the page handed to this worker (`web_thread_run` in web/play.js's worker).
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn web_thread_run(job: u32) {
    // SAFETY: made by `start` below from Box::into_raw, and handed over exactly once.
    let job = unsafe { Box::from_raw(job as usize as *mut Job) };
    job();
}

fn start(job: Job) {
    crate::js::spawn(Box::into_raw(Box::new(job)) as usize as u32);
}

struct Packet<T> {
    done: Mutex<Option<Result<T>>>,
    ready: Condvar,
}

pub struct JoinHandle<T> {
    packet: Arc<Packet<T>>,
    /// Kept so is_finished stays true after the result is there.
    thread: Thread,
}

impl<T> std::fmt::Debug for JoinHandle<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JoinHandle")
    }
}

impl<T> JoinHandle<T> {
    pub fn is_finished(&self) -> bool {
        self.packet.done.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    pub fn thread(&self) -> &Thread {
        &self.thread
    }

    /// The main thread can only take a result that is there: it spins for one that isn't.
    pub fn join(self) -> Result<T> {
        wait(&self.packet)
    }
}

fn wait<T>(p: &Packet<T>) -> Result<T> {
    loop {
        let mut d = p.done.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = d.take() {
            return r;
        }
        if crate::on_main() {
            drop(d);
            std::hint::spin_loop();
        } else {
            drop(p.ready.wait(d));
        }
    }
}

/// A job that leaves its result (or its panic) in the packet.
fn packed<'a, T: Send + 'a>(f: impl FnOnce() -> T + Send + 'a) -> (Arc<Packet<T>>, Box<dyn FnOnce() + Send + 'a>) {
    let p = Arc::new(Packet { done: Mutex::new(None), ready: Condvar::new() });
    let q = p.clone();
    let job = move || {
        let r = catch_unwind(AssertUnwindSafe(f));
        *q.done.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
        q.ready.notify_all();
    };
    (p, Box::new(job))
}

pub fn spawn<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
    let (packet, job) = packed(f);
    start(job);
    JoinHandle { packet, thread: current() }
}

#[derive(Debug, Default)]
pub struct Builder;

impl Builder {
    pub fn new() -> Self {
        Self
    }
    pub fn name(self, _: String) -> Self {
        self
    }
    pub fn stack_size(self, _: usize) -> Self {
        self
    }
    pub fn spawn<T: Send + 'static>(self, f: impl FnOnce() -> T + Send + 'static) -> io::Result<JoinHandle<T>> {
        Ok(spawn(f))
    }
}

pub fn sleep(d: Duration) {
    if !crate::on_main() {
        let m = std::sync::Mutex::new(());
        let g = m.lock().unwrap();
        let _ = std::sync::Condvar::new().wait_timeout(g, d);
    }
}

pub fn yield_now() {
    std::hint::spin_loop()
}

pub fn available_parallelism() -> io::Result<std::num::NonZero<usize>> {
    Ok(const { std::num::NonZero::new(4).unwrap() })
}

pub struct Scope<'scope, 'env: 'scope> {
    waits: Mutex<Vec<Arc<Packet<()>>>>,
    _scope: PhantomData<&'scope mut &'scope ()>,
    _env: PhantomData<&'env mut &'env ()>,
}

pub struct ScopedJoinHandle<'scope, T> {
    packet: Arc<Packet<T>>,
    _scope: PhantomData<&'scope ()>,
}

impl<T> ScopedJoinHandle<'_, T> {
    pub fn join(self) -> Result<T> {
        wait(&self.packet)
    }
    pub fn is_finished(&self) -> bool {
        self.packet.done.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }
}

impl<'scope, 'env> Scope<'scope, 'env> {
    /// On the main thread the job runs here and now: it could not sleep until a worker is done.
    pub fn spawn<T: Send + 'scope>(&'scope self, f: impl FnOnce() -> T + Send + 'scope) -> ScopedJoinHandle<'scope, T> {
        if crate::on_main() {
            let (packet, job) = packed(f);
            job();
            return ScopedJoinHandle { packet, _scope: PhantomData };
        }
        let over = Arc::new(Packet { done: Mutex::new(None), ready: Condvar::new() });
        let (packet, job) = packed(f);
        let o = over.clone();
        let whole: Box<dyn FnOnce() + Send + 'scope> = Box::new(move || {
            job();
            *o.done.lock().unwrap_or_else(|e| e.into_inner()) = Some(Ok(()));
            o.ready.notify_all();
        });
        // SAFETY: `scope` waits for every job before it returns, so what they borrow outlives them.
        let whole: Job = unsafe { std::mem::transmute(whole) };
        self.waits.lock().unwrap_or_else(|e| e.into_inner()).push(over);
        start(whole);
        ScopedJoinHandle { packet, _scope: PhantomData }
    }
}

pub fn scope<'env, T>(f: impl for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> T) -> T {
    let s = Scope { waits: Mutex::new(Vec::new()), _scope: PhantomData, _env: PhantomData };
    let r = catch_unwind(AssertUnwindSafe(|| f(&s)));
    loop {
        let next = s.waits.lock().unwrap_or_else(|e| e.into_inner()).pop();
        match next {
            Some(w) => drop(wait(&w)),
            None => break,
        }
    }
    r.unwrap_or_else(|e| std::panic::resume_unwind(e))
}
