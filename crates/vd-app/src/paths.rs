use fastframe_dirs::{App, Dirs, Mode};
use std::fmt;
use std::path::PathBuf;

const APP_DIRS: App = App {
    not_copied: &["instance", "video-deck.log", "panic.log"],
    ..App::new("video-deck", "io.github", "moonyxk", "VideoDeck")
};

#[derive(Debug)]
pub struct AppPaths {
    pub dirs: Dirs,
    pub mode: String,
}

#[derive(Debug)]
pub enum PathsError {
    NoPlatformDirectory,
}

impl fmt::Display for PathsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPlatformDirectory => {
                formatter.write_str("no platform application directory is available")
            }
        }
    }
}

impl std::error::Error for PathsError {}

impl AppPaths {
    pub fn discover() -> Result<Self, PathsError> {
        let discovery = APP_DIRS.discover(|_, _| Ok(()));
        let dirs = discovery.dirs.ok_or(PathsError::NoPlatformDirectory)?;
        let mode = match discovery.mode {
            Mode::Installed => "installed".to_owned(),
            Mode::Portable { folder, .. } => format!("portable ({})", folder.display()),
            Mode::Fallback { folder, error } => {
                format!("fallback at {}: {error}", folder.display())
            }
        };
        Ok(Self { dirs, mode })
    }

    pub fn log_file(&self) -> PathBuf {
        self.dirs.state.join("video-deck.log")
    }

    pub fn panic_file(&self) -> PathBuf {
        self.dirs.state.join("panic.log")
    }
}
