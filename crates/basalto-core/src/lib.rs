//! Basalto's core: domain, application services, backend adapters and
//! infrastructure. It contains no `unsafe` code, and the compiler enforces that.
//!
//! Supported target: Linux. The code uses the standard library's Unix
//! interfaces (`std::os::unix`) without conditional compilation, so the crate
//! builds for Unix targets only, and it is developed and tested on Linux. The
//! binaries it includes (the managed vkBasalt build and the preview tools) run
//! on Linux x86-64 with glibc only; `infrastructure::bundled_payloads_supported`
//! is the one check for that.
#![forbid(unsafe_code)]

pub mod application;
pub mod backends;
pub mod domain;
pub mod error;
pub mod infrastructure;

#[cfg(test)]
mod test_support;
