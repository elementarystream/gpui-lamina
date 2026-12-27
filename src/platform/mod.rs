//! What the toolkit does not offer of the system. Only a Mac has any of it;
//! elsewhere the functions do nothing. Call them on the main thread.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
mod other;
#[cfg(not(target_os = "macos"))]
pub use other::*;
