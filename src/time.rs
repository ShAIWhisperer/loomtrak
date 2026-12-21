//! Clock types that work both natively and in the browser.
//!
//! `std::time::Instant` panics on `wasm32-unknown-unknown`, so the web build
//! uses `web-time` (backed by `performance.now()`); native builds use std.

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::{Duration, Instant};
#[cfg(target_arch = "wasm32")]
pub use web_time::{Duration, Instant};
