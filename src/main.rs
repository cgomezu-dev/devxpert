mod agents;
mod codex;
mod diagnostics;
mod epics;
mod execution;
mod followup;
mod models;
mod monitor;
mod orchestration;
mod sessions;
mod storage;
mod tasks;
mod team;
mod ui;
use eframe::{egui, NativeOptions};
use ui::AgentTeamApp;
fn main() -> eframe::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--agent-worker" {
        if let Err(e) = sessions::worker(&args[2], &args[3]) {
            diagnostics::record(&format!("worker connection failed: {e}"));
            eprintln!("{e}");
            std::process::exit(1)
        }
        return Ok(());
    }
    diagnostics::record("desktop starting");
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(loc) = info.location() {
            diagnostics::record(&format!("panic at {loc}"))
        }
        previous(info);
    }));
    let options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1500.0, 900.0])
            .with_min_inner_size([1100.0, 700.0])
            .with_title("Devxpert — Multi-Agent Engineering Hub"),
        ..Default::default()
    };

    eframe::run_native(
        "Devxpert — Multi-Agent Engineering Hub",
        options,
        Box::new(|cc| Ok(Box::new(AgentTeamApp::new(cc)))),
    )
}
