//! Optima's platform-independent state. No HWNDs, threads or ambient permissions.
#[forbid(unsafe_code)]
pub mod model;
#[cfg(windows)]
pub mod win;
