//! std's sync with locks that spin instead of sleeping on the main thread (a browser traps a sleep there). The client
//! holds its locks briefly, so the spin is short.

use std::ops::Deref;
pub use std::sync::{
    Arc, Barrier, BarrierWaitResult, LockResult, MutexGuard, Once, OnceState, PoisonError, RwLockReadGuard,
    RwLockWriteGuard, TryLockError, TryLockResult, WaitTimeoutResult, Weak, atomic,
};
use std::time::Duration;

fn spin<G>(mut attempt: impl FnMut() -> TryLockResult<G>) -> LockResult<G> {
    loop {
        match attempt() {
            Ok(g) => return Ok(g),
            Err(TryLockError::Poisoned(e)) => return Err(e),
            Err(TryLockError::WouldBlock) => std::hint::spin_loop(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Mutex<T: ?Sized>(std::sync::Mutex<T>);

impl<T> Mutex<T> {
    pub const fn new(t: T) -> Self {
        Self(std::sync::Mutex::new(t))
    }
    pub fn into_inner(self) -> LockResult<T> {
        self.0.into_inner()
    }
}

impl<T: ?Sized> Mutex<T> {
    pub fn lock(&self) -> LockResult<MutexGuard<'_, T>> {
        if crate::on_main() { spin(|| self.0.try_lock()) } else { self.0.lock() }
    }
    pub fn try_lock(&self) -> TryLockResult<MutexGuard<'_, T>> {
        self.0.try_lock()
    }
    pub fn get_mut(&mut self) -> LockResult<&mut T> {
        self.0.get_mut()
    }
    pub fn is_poisoned(&self) -> bool {
        self.0.is_poisoned()
    }
    pub fn clear_poison(&self) {
        self.0.clear_poison()
    }
}

impl<T> From<T> for Mutex<T> {
    fn from(t: T) -> Self {
        Self::new(t)
    }
}

#[derive(Debug, Default)]
pub struct RwLock<T: ?Sized>(std::sync::RwLock<T>);

impl<T> RwLock<T> {
    pub const fn new(t: T) -> Self {
        Self(std::sync::RwLock::new(t))
    }
    pub fn into_inner(self) -> LockResult<T> {
        self.0.into_inner()
    }
}

impl<T: ?Sized> RwLock<T> {
    pub fn read(&self) -> LockResult<RwLockReadGuard<'_, T>> {
        if crate::on_main() { spin(|| self.0.try_read()) } else { self.0.read() }
    }
    pub fn write(&self) -> LockResult<RwLockWriteGuard<'_, T>> {
        if crate::on_main() { spin(|| self.0.try_write()) } else { self.0.write() }
    }
    pub fn try_read(&self) -> TryLockResult<RwLockReadGuard<'_, T>> {
        self.0.try_read()
    }
    pub fn try_write(&self) -> TryLockResult<RwLockWriteGuard<'_, T>> {
        self.0.try_write()
    }
    pub fn get_mut(&mut self) -> LockResult<&mut T> {
        self.0.get_mut()
    }
}

/// On the main thread a wait only lets go of the lock for a moment; its callers look again in a loop, as they must
/// for spurious wake-ups anyway.
#[derive(Debug, Default)]
pub struct Condvar(std::sync::Condvar);

impl Condvar {
    pub const fn new() -> Self {
        Self(std::sync::Condvar::new())
    }
    pub fn wait<'a, T>(&self, g: MutexGuard<'a, T>) -> LockResult<MutexGuard<'a, T>> {
        assert!(!crate::on_main(), "waiting on the page's main thread");
        self.0.wait(g)
    }
    pub fn wait_while<'a, T>(
        &self,
        mut g: MutexGuard<'a, T>,
        mut f: impl FnMut(&mut T) -> bool,
    ) -> LockResult<MutexGuard<'a, T>> {
        while f(&mut g) {
            g = self.wait(g)?;
        }
        Ok(g)
    }
    pub fn wait_timeout<'a, T>(
        &self,
        g: MutexGuard<'a, T>,
        d: Duration,
    ) -> LockResult<(MutexGuard<'a, T>, WaitTimeoutResult)> {
        assert!(!crate::on_main(), "waiting on the page's main thread");
        self.0.wait_timeout(g, d)
    }
    pub fn notify_one(&self) {
        self.0.notify_one()
    }
    pub fn notify_all(&self) {
        self.0.notify_all()
    }
}

/// A cell set once; two threads that race for the first value wait by spinning.
#[derive(Debug)]
pub struct OnceLock<T> {
    cell: std::sync::OnceLock<T>,
    busy: Mutex<()>,
}

impl<T> Default for OnceLock<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> Clone for OnceLock<T> {
    fn clone(&self) -> Self {
        self.get().cloned().map_or_else(Self::new, Self::from)
    }
}

impl<T> From<T> for OnceLock<T> {
    fn from(t: T) -> Self {
        Self { cell: t.into(), busy: Mutex::new(()) }
    }
}

impl<T> OnceLock<T> {
    pub const fn new() -> Self {
        Self { cell: std::sync::OnceLock::new(), busy: Mutex::new(()) }
    }
    pub fn get(&self) -> Option<&T> {
        self.cell.get()
    }
    pub fn get_mut(&mut self) -> Option<&mut T> {
        self.cell.get_mut()
    }
    pub fn set(&self, t: T) -> Result<(), T> {
        let _held = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        self.cell.set(t)
    }
    pub fn get_or_init(&self, f: impl FnOnce() -> T) -> &T {
        if let Some(t) = self.cell.get() {
            return t;
        }
        let _held = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        if self.cell.get().is_none() {
            let _ = self.cell.set(f());
        }
        self.cell.get().unwrap()
    }
    pub fn into_inner(self) -> Option<T> {
        self.cell.into_inner()
    }
    pub fn take(&mut self) -> Option<T> {
        self.cell.take()
    }
}

pub struct LazyLock<T, F = fn() -> T> {
    cell: OnceLock<T>,
    init: F,
}

impl<T, F> LazyLock<T, F> {
    pub const fn new(init: F) -> Self {
        Self { cell: OnceLock::new(), init }
    }
}

impl<T, F: Fn() -> T> Deref for LazyLock<T, F> {
    type Target = T;
    fn deref(&self) -> &T {
        self.cell.get_or_init(|| (self.init)())
    }
}

/// std's channels, over the locks above.
pub mod mpsc {
    use super::{Arc, Condvar, Mutex, MutexGuard};
    use crate::time::Instant;
    use std::collections::VecDeque;
    pub use std::sync::mpsc::{RecvError, RecvTimeoutError, SendError, TryRecvError, TrySendError};
    use std::time::Duration;

    struct State<T> {
        queue: VecDeque<T>,
        senders: usize,
        open: bool,
    }

    struct Shared<T> {
        state: Mutex<State<T>>,
        filled: Condvar,
        drained: Condvar,
        bound: Option<usize>,
    }

    impl<T> Shared<T> {
        fn lock(&self) -> MutexGuard<'_, State<T>> {
            self.state.lock().unwrap_or_else(|e| e.into_inner())
        }
    }

    macro_rules! sender {
        ($n:ident) => {
            pub struct $n<T>(Arc<Shared<T>>);
            impl<T> Clone for $n<T> {
                fn clone(&self) -> Self {
                    self.0.lock().senders += 1;
                    Self(self.0.clone())
                }
            }
            impl<T> Drop for $n<T> {
                fn drop(&mut self) {
                    self.0.lock().senders -= 1;
                    self.0.filled.notify_all();
                }
            }
            impl<T> std::fmt::Debug for $n<T> {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str(stringify!($n))
                }
            }
        };
    }
    sender!(Sender);
    sender!(SyncSender);

    impl<T> Sender<T> {
        pub fn send(&self, t: T) -> Result<(), SendError<T>> {
            let mut s = self.0.lock();
            if !s.open {
                return Err(SendError(t));
            }
            s.queue.push_back(t);
            drop(s);
            self.0.filled.notify_one();
            Ok(())
        }
    }

    impl<T> SyncSender<T> {
        pub fn try_send(&self, t: T) -> Result<(), TrySendError<T>> {
            let mut s = self.0.lock();
            if !s.open {
                return Err(TrySendError::Disconnected(t));
            }
            if self.0.bound.is_some_and(|b| s.queue.len() >= b.max(1)) {
                return Err(TrySendError::Full(t));
            }
            s.queue.push_back(t);
            drop(s);
            self.0.filled.notify_one();
            Ok(())
        }
        pub fn send(&self, mut t: T) -> Result<(), SendError<T>> {
            loop {
                match self.try_send(t) {
                    Ok(()) => return Ok(()),
                    Err(TrySendError::Disconnected(b)) => return Err(SendError(b)),
                    Err(TrySendError::Full(b)) => t = b,
                }
                let s = self.0.lock();
                if s.open && self.0.bound.is_some_and(|b| s.queue.len() >= b.max(1)) {
                    let _ = self.0.drained.wait_timeout(s, Duration::from_millis(50));
                }
            }
        }
    }

    pub struct Receiver<T>(Arc<Shared<T>>);

    impl<T> std::fmt::Debug for Receiver<T> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Receiver")
        }
    }

    impl<T> Drop for Receiver<T> {
        fn drop(&mut self) {
            let left = {
                let mut s = self.0.lock();
                s.open = false;
                std::mem::take(&mut s.queue)
            };
            drop(left);
            self.0.drained.notify_all();
        }
    }

    impl<T> Receiver<T> {
        pub fn try_recv(&self) -> Result<T, TryRecvError> {
            let mut s = self.0.lock();
            match s.queue.pop_front() {
                Some(t) => {
                    drop(s);
                    self.0.drained.notify_one();
                    Ok(t)
                }
                None if s.senders == 0 => Err(TryRecvError::Disconnected),
                None => Err(TryRecvError::Empty),
            }
        }
        pub fn recv(&self) -> Result<T, RecvError> {
            loop {
                match self.try_recv() {
                    Ok(t) => return Ok(t),
                    Err(TryRecvError::Disconnected) => return Err(RecvError),
                    Err(TryRecvError::Empty) => {}
                }
                let s = self.0.lock();
                if s.queue.is_empty() && s.senders > 0 {
                    drop(self.0.filled.wait(s));
                }
            }
        }
        /// On the main thread: what is there now, since it can't wait.
        pub fn recv_timeout(&self, d: Duration) -> Result<T, RecvTimeoutError> {
            let end = Instant::now() + d;
            loop {
                match self.try_recv() {
                    Ok(t) => return Ok(t),
                    Err(TryRecvError::Disconnected) => return Err(RecvTimeoutError::Disconnected),
                    Err(TryRecvError::Empty) => {}
                }
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() || crate::on_main() {
                    return Err(RecvTimeoutError::Timeout);
                }
                let s = self.0.lock();
                if s.queue.is_empty() && s.senders > 0 {
                    drop(self.0.filled.wait_timeout(s, left));
                }
            }
        }
        pub fn try_iter(&self) -> impl Iterator<Item = T> + '_ {
            std::iter::from_fn(|| self.try_recv().ok())
        }
        pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
            std::iter::from_fn(|| self.recv().ok())
        }
    }

    impl<T> IntoIterator for Receiver<T> {
        type Item = T;
        type IntoIter = IntoIter<T>;
        fn into_iter(self) -> IntoIter<T> {
            IntoIter(self)
        }
    }

    pub struct IntoIter<T>(Receiver<T>);

    impl<T> Iterator for IntoIter<T> {
        type Item = T;
        fn next(&mut self) -> Option<T> {
            self.0.recv().ok()
        }
    }

    fn shared<T>(bound: Option<usize>) -> Arc<Shared<T>> {
        Arc::new(Shared {
            state: Mutex::new(State { queue: VecDeque::new(), senders: 1, open: true }),
            filled: Condvar::new(),
            drained: Condvar::new(),
            bound,
        })
    }

    pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
        let s = shared(None);
        (Sender(s.clone()), Receiver(s))
    }

    pub fn sync_channel<T>(bound: usize) -> (SyncSender<T>, Receiver<T>) {
        let s = shared(Some(bound));
        (SyncSender(s.clone()), Receiver(s))
    }
}
