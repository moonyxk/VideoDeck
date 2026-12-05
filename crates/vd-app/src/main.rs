mod app;
mod ffmpeg;
mod paths;
mod theme;
#[cfg(test)]
mod ui_capture;

use app::VideoDeckApp;
use eframe::egui;
use fastframe_instance::{Claim, Slot};
use paths::AppPaths;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let paths = AppPaths::discover()?;
    fastframe_log::Logging::new("video-deck", env!("CARGO_PKG_VERSION"))
        .filter("warn,videodeck=trace")
        .file(paths.log_file())
        .panic_log(paths.panic_file())
        .init()?;
    log::info!("directory mode: {}", paths.mode);

    let _instance = match Slot::new("io.github.moonyxk.VideoDeck")
        .claim("show", |_| Some("VideoDeck is already running".to_owned()))
    {
        Claim::First(guard) => guard,
        Claim::Running(reply) => {
            log::info!("a running VideoDeck instance answered: {reply}");
            return Ok(());
        }
        Claim::Declined => {
            log::warn!("a running VideoDeck instance declined launch");
            return Ok(());
        }
        Claim::Unanswered => {
            log::warn!("a running VideoDeck instance did not answer");
            return Ok(());
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("io.github.moonyxk.VideoDeck")
            .with_inner_size(egui::vec2(1280.0, 800.0))
            .with_min_inner_size(egui::vec2(960.0, 640.0)),
        ..eframe::NativeOptions::default()
    };
    let state_directory = paths.dirs.state.clone();
    eframe::run_native(
        "VideoDeck",
        options,
        Box::new(|creation| {
            fastframe_fonts::FontSetup::default().install(&creation.egui_ctx);
            theme::apply(&creation.egui_ctx);
            Ok(Box::new(VideoDeckApp::new_with_state(
                &creation.egui_ctx,
                state_directory,
            )?))
        }),
    )?;
    Ok(())
}
