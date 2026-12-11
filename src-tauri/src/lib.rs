//! OpenKinetic core: audio capture, speech-to-text, reconciliation and event delivery.

pub mod audio;
pub mod bench;
pub mod cli;
pub mod commands;
pub mod config;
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
pub mod webspeech;
pub mod speech;
pub mod vad;

pub fn run() {
    // Defaults, then config.json, then command-line flags.
    let (base, config_error) = match config::default_config_path() {
        Some(path) => config::apply_config_file(cli::CliArgs::default(), &path),
        None => (cli::CliArgs::default(), None),
    };
    let cli = match cli::parse_args_from(base, std::env::args().skip(1)) {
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
            let inlet = webspeech::SpeechInlet::new();
            let servers = server::RealServerStarter { port: cli.port, assets: Arc::new(server::assets::EmbeddedAssets), inlet: inlet.clone() };
            let manager = session::SessionManager::new(hub, Arc::new(metrics::LatencyProbe::new()), Box::new(overlay), Box::new(servers)).with_inlet(inlet);
            tauri::Manager::manage(app, commands::AppState { manager, cli: cli.clone(), models_dir: models_dir.clone(), config_error: config_error.as_ref().map(error::to_payload) });

            // Build the menu-bar Tray_Icon (Requirement 2.1). `tray_ready` records whether this
            // succeeded so a later setup step can pick the activation policy from it
            // (Requirement 1.1, 3.2, 3.3); a failure here must never panic or abort startup
            // (Requirement 3.3), so OpenKinetic keeps running in the regular activation mode.
            let tray_ready = match overlay::tray::build_tray(app.handle()) {
                Ok(tray) => {
                    // Keep the TrayIcon alive for the app's lifetime: dropping it removes the
                    // icon from the menu bar.
                    tauri::Manager::manage(app, tray);
                    true
                }
                Err(err) => {
                    eprintln!("openkinetic: failed to build tray icon, continuing without it: {err}");
                    false
                }
            };

            // Apply the activation policy decided from (OS, tray_ready) (Requirement 1.1, 3.2,
            // 3.3). `set_activation_policy` is a macOS-only AppKit API; on other platforms the
            // decision is always `Regular`, so there is nothing to apply there.
            #[cfg(target_os = "macos")]
            let target_os = overlay::activation::TargetOs::MacOs;
            #[cfg(not(target_os = "macos"))]
            let target_os = overlay::activation::TargetOs::Other;
            let policy = overlay::activation::desired_policy(target_os, tray_ready);

            #[cfg(target_os = "macos")]
            {
                let activation_policy = match policy {
                    overlay::activation::ActivationPolicyChoice::Accessory => tauri::ActivationPolicy::Accessory,
                    overlay::activation::ActivationPolicyChoice::Regular => tauri::ActivationPolicy::Regular,
                };
                match app.handle().set_activation_policy(activation_policy) {
                    Ok(()) => overlay::tray::ACCESSORY_ACTIVE.store(
                        policy == overlay::activation::ActivationPolicyChoice::Accessory,
                        std::sync::atomic::Ordering::Relaxed,
                    ),
                    Err(err) => eprintln!("openkinetic: failed to set activation policy, continuing as regular app: {err}"),
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = policy;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let accessory = overlay::tray::ACCESSORY_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
                if overlay::tray::should_hide_on_close(window.label(), accessory) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::session::start_session,
            commands::session::stop_session,
            commands::session::set_style,
            commands::session::set_overlay_options,
            commands::session::latency_samples_ms,
            commands::session::app_info,
            commands::session::list_input_devices,
            commands::session::webspeech_url,
            commands::session::open_webspeech_page,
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
