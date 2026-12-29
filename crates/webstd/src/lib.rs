//! `std` for the browser build. The client's main.rs names this crate `std` on wasm32, so its code stays as it is for
//! the desktop: everything is the real std's but what a browser has no std for (files, threads, clocks) and the locks,
//! which must never sleep on the page's main thread.
//!
//! Files: paths under [`fs::GAME`] are the game's, read over HTTP from the site and never written; the rest is kept in
//! memory. Threads: web workers sharing this memory (needs the page to be cross-origin isolated).

#![feature(stdarch_wasm_atomic_wait)]

pub use std::*;

mod js;
mod main_only;
pub use main_only::MainOnly;

pub mod fs;
pub mod net;
pub mod sync;
pub mod thread;

pub mod process {
    pub use std::process::*;
    /// A page has no process of its own to name.
    pub fn id() -> u32 {
        1
    }
}

pub mod env {
    pub use std::env::*;
    /// In memory, as every file but the game's.
    pub fn temp_dir() -> std::path::PathBuf {
        "/tmp".into()
    }
}

pub mod time {
    pub use std::time::{Duration, TryFromFloatSecsError};
    pub use web_time::{Instant, SystemTime, SystemTimeError, UNIX_EPOCH};
}

/// Whether this is the page's main thread, which may not sleep.
pub fn on_main() -> bool {
    js::on_main()
}
