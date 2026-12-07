//! The game's files, web/static, built into the binary (build.rs lists them).

use crate::server::Files;

include!(concat!(env!("OUT_DIR"), "/static_files.rs"));

/// The game's files by their path under web/static.
pub fn files() -> Files {
    STATIC_FILES.iter().copied().collect()
}
