//! Whether something is on disk, asked through std::fs: in a browser that is crates/webstd's, which std's own Path
//! methods know nothing of.

use std::path::Path;

pub trait OnDisk {
    fn file_there(&self) -> bool;
    fn dir_there(&self) -> bool;
    fn there(&self) -> bool;
}

impl OnDisk for Path {
    fn file_there(&self) -> bool {
        std::fs::metadata(self).is_ok_and(|m| m.is_file())
    }
    fn dir_there(&self) -> bool {
        std::fs::metadata(self).is_ok_and(|m| m.is_dir())
    }
    fn there(&self) -> bool {
        std::fs::metadata(self).is_ok()
    }
}
