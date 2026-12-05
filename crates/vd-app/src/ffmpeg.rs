use std::ffi::OsString;
use std::process::Command;

#[cfg(target_os = "windows")]
const INSTALLER: &str = include_str!("../../../install.ps1");

pub fn is_available() -> bool {
    Command::new(ffmpeg_executable())
        .arg("-version")
        .output()
        .is_ok_and(|output| output.status.success())
}

fn ffmpeg_executable() -> OsString {
    std::env::var_os("VIDEODECK_FFMPEG").unwrap_or_else(|| OsString::from("ffmpeg"))
}

#[cfg(target_os = "windows")]
mod windows {
    use super::INSTALLER;
    use serde::Deserialize;
    use std::fs;
    use std::io;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use thiserror::Error;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "camelCase")]
    pub struct Status {
        pub state: String,
        pub message: String,
        pub exit_code: i32,
        pub process_id: u32,
        pub ffmpeg_path: String,
        pub ffmpeg_version: String,
        pub log_path: String,
        pub status_file: String,
    }

    impl Status {
        pub fn is_finished(&self) -> bool {
            !matches!(self.state.as_str(), "started" | "running" | "installing")
        }

        pub fn is_success(&self) -> bool {
            matches!(
                self.state.as_str(),
                "available" | "already-installed" | "completed"
            )
        }
    }

    #[derive(Debug, Error)]
    pub enum Error {
        #[error("could not prepare the FFmpeg installer: {0}")]
        Io(#[from] io::Error),
        #[error("could not decode installer status: {0}")]
        Status(#[from] serde_json::Error),
        #[error("PowerShell installer failed: {0}")]
        PowerShell(String),
    }

    #[derive(Clone, Debug)]
    pub struct Installer {
        script: PathBuf,
        status_file: PathBuf,
        log_file: PathBuf,
    }

    impl Installer {
        pub fn new(state_directory: impl Into<PathBuf>) -> Self {
            let directory = state_directory.into().join("ffmpeg");
            Self {
                script: directory.join("install.ps1"),
                status_file: directory.join("status.json"),
                log_file: directory.join("install.log"),
            }
        }

        pub fn start(&self) -> Result<Status, Error> {
            self.materialize()?;
            let output = Command::new("powershell.exe")
                .creation_flags(CREATE_NO_WINDOW)
                .args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(&self.script)
                .args(["-Action", "Install", "-Scope", "User"])
                .arg("-Background")
                .arg("-Quiet")
                .arg("-Json")
                .arg("-StatusFile")
                .arg(&self.status_file)
                .arg("-LogPath")
                .arg(&self.log_file)
                .output()?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let status = serde_json::from_str::<Status>(stdout.trim())?;
            if !output.status.success() || status.exit_code != 0 {
                return Err(Error::PowerShell(if stderr.trim().is_empty() {
                    status.message
                } else {
                    format!("{} ({})", status.message, stderr.trim())
                }));
            }
            Ok(status)
        }

        pub fn poll(&self) -> Result<Option<Status>, Error> {
            if !self.status_file.exists() {
                return Ok(None);
            }
            let status = fs::read_to_string(&self.status_file)?;
            Ok(Some(serde_json::from_str(&status)?))
        }

        pub fn activate(&self, status: &Status) -> bool {
            let path = Path::new(&status.ffmpeg_path);
            if status.ffmpeg_path.is_empty() || !path.is_file() {
                return false;
            }
            std::env::set_var("VIDEODECK_FFMPEG", path);
            super::is_available()
        }

        pub fn log_file(&self) -> &Path {
            &self.log_file
        }

        fn materialize(&self) -> Result<(), Error> {
            let directory = self
                .script
                .parent()
                .expect("FFmpeg installer path always has a parent");
            fs::create_dir_all(directory)?;
            if fs::read_to_string(&self.script).is_ok_and(|existing| existing == INSTALLER) {
                return Ok(());
            }
            fs::write(&self.script, INSTALLER)?;
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::{SystemTime, UNIX_EPOCH};

        #[test]
        fn embedded_installer_uses_winget_and_supports_background_mode() {
            assert!(INSTALLER.contains("winget.exe"));
            assert!(INSTALLER.contains("[switch]$Background"));
            assert!(INSTALLER.contains("-disable-interactivity"));
        }

        #[test]
        fn materializes_installer_in_state_directory() -> Result<(), Error> {
            let suffix = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "videodeck-installer-test-{}-{suffix}",
                std::process::id()
            ));
            let installer = Installer::new(&directory);
            installer.materialize()?;
            assert_eq!(fs::read_to_string(&installer.script)?, INSTALLER);
            fs::remove_dir_all(directory)?;
            Ok(())
        }
    }
}

#[cfg(target_os = "windows")]
pub use windows::Installer;
