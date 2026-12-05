use crate::{app::VideoDeckApp, theme};
use egui_kittest::Harness;
use std::path::PathBuf;

#[test]
#[ignore = "renders the GUI with wgpu; run manually for design reviews"]
fn ui_capture() {
    let output = std::env::var_os("VIDEODECK_CAPTURE_DIR").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-captures"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&output).expect("capture directory is writable");

    for (name, width, height) in [("960x640", 960.0, 640.0), ("1280x800", 1280.0, 800.0)] {
        let path = output.join(format!("control-surface-{name}.png"));
        std::thread::spawn(move || {
            let mut harness = Harness::builder()
                .with_size(eframe::egui::vec2(width, height))
                .with_max_steps(12)
                .with_accessibility_check(true)
                .wgpu()
                .build_eframe(|creation| {
                    fastframe_fonts::FontSetup::default().install(&creation.egui_ctx);
                    theme::apply(&creation.egui_ctx);
                    VideoDeckApp::new(&creation.egui_ctx).expect("control surface starts")
                });
            harness.run_steps(6);
            harness
                .render()
                .expect("wgpu render succeeds")
                .save(&path)
                .expect("capture is saved");
        })
        .join()
        .expect("capture thread succeeds");
    }
}
