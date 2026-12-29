//! Own a disposable test directory across early returns and unwinding.

pub struct FixtureDir(pub std::path::PathBuf);

impl Drop for FixtureDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
