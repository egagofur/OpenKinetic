//! OpenKinetic core: audio capture, speech-to-text, reconciliation and event delivery.

pub mod audio;
pub mod bench;
pub mod cli;
pub mod commands;
pub mod diagnose;
pub mod error;
pub mod events;
pub mod metrics;
pub mod overlay;
pub mod pipeline;
pub mod redact;
pub mod server;
pub mod session;
pub mod testing;
pub mod speech;
pub mod vad;

pub fn run() {
    let cli = match cli::parse_args(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(message) => {
            eprintln!("openkinetic: {message}");
            std::process::exit(2);
        }
    };
    let models_dir = commands::models::find_models_dir(&commands::models::default_models_dir_candidates())
        .or_else(commands::models::app_support_models_dir)
        .unwrap_or_else(|| std::path::PathBuf::from("models"));

    if cli.check {
        let (report, ok) = diagnose::report(&cli, &models_dir);
        println!("{report}");
        std::process::exit(if ok { 0 } else { 1 });
    }

    let app = tauri::Builder::default()
        .setup(move |app| {
            use std::sync::Arc;
            let hub = events::hub::EventHub::new(Arc::new(events::RealMonoClock::new()), 1024);
            let overlay = overlay::TauriOverlay(app.handle().clone());
            let servers = server::RealServerStarter { port: cli.port, assets: Arc::new(server::assets::EmbeddedAssets) };
            let manager = session::SessionManager::new(hub, Arc::new(metrics::LatencyProbe::new()), Box::new(overlay), Box::new(servers));
            tauri::Manager::manage(app, commands::AppState { manager, cli: cli.clone(), models_dir: models_dir.clone() });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::session::start_session,
            commands::session::stop_session,
            commands::session::latency_samples_ms,
            commands::session::app_info,
            commands::subscribe::subscribe_events,
        ])
        .build(tauri::generate_context!())
        .expect("error while building OpenKinetic");

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            // Release the microphone and drop buffers even when the window is closed mid-session.
            if let Some(state) = tauri::Manager::try_state::<commands::AppState>(handle) {
                state.manager.stop();
            }
        }
    });
}
