//! Chromium: native Rust client for Minecraft Java Edition 26.3 gameplay.
// The browser build's allocator (wasm_alloc) is the only unsafe code here.
#![cfg_attr(not(target_family = "wasm"), forbid(unsafe_code))]
#![cfg_attr(target_family = "wasm", deny(unsafe_code))]
mod game;
#[cfg(target_family = "wasm")]
#[allow(unsafe_code)]
mod wasm_alloc;

#[cfg(target_family = "wasm")]
#[global_allocator]
static ALLOCATOR: wasm_alloc::Locked = wasm_alloc::Locked::new();

use chromium_client::{crash, logging};

/// The mod API level this game serves, kept in the program for the launcher
/// to read without running it (`chromium_mods::api_level::MARK`). `main`
/// reads it, so the linker keeps it.
static MOD_API_LEVEL: [u8; 28] = chromium_mods::api_level::MARK;

#[cfg(not(target_family = "wasm"))]
fn main() {
    std::hint::black_box(&MOD_API_LEVEL);
    chromium_client::telemetry::mark_start();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let game_args = args.iter().take_while(|a| *a != "--dedicated");
    let help = game_args
        .clone()
        .any(|a| a == "--help" || a == "-h" || a == "--launch-api");
    // --home before the log opens in it.
    if let Some(dir) = game_args.clone().skip_while(|a| *a != "--home").nth(1) {
        logging::set_game_home(std::path::absolute(dir).unwrap_or_else(|_| dir.into()));
    }
    // The dedicated server logs in its own folder (--game-dir's), as vanilla's does; the game in its home.
    let (home, side, thread) = if args.iter().any(|a| a == "--dedicated") {
        let folder = game_args
            .clone()
            .skip_while(|a| *a != "--game-dir" && *a != "--gameDir")
            .nth(1)
            .and_then(|dir| std::path::absolute(dir).ok())
            .unwrap_or_else(|| ".".into());
        (folder, "server", "Server thread")
    } else {
        (logging::game_home(), "client", "Render thread")
    };
    if !help {
        logging::init(&home, thread);
        // The log's first line names the build, so a bug report that carries the log says which one it was.
        log::info!("Chromium {}", crash::version());
        crash::install(home.clone(), side);
    }
    if let Err(error) = game::run() {
        // A bad command line is the caller's mistake, not a crash: no report.
        let usage = error.is::<game::UsageError>();
        log::error!("Chromium: {error}");
        logging::flush();
        // The report's path is the last line on stderr (crash::SAVED_LINE).
        if !help && !usage {
            crash::report_error(&home, side, &*error);
        }
        // Started from Explorer, the console window closes with the game:
        // keep the message on screen until it is read.
        #[cfg(windows)]
        if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
            eprintln!("Press Enter to close.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(if usage {
            game::exit_code::USAGE
        } else {
            game::exit_code::ERROR
        });
    }
    logging::flush();
}

#[cfg(target_family = "wasm")]
fn main() {}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn browser_main() {
    if web_sys::window().is_none() { return; }
    std::panic::set_hook(Box::new(|info| {
        game::browser::failure(&format!("Chromium Rust panic: {info}"))
    }));
    wasm_bindgen_futures::spawn_local(async {
        if let Err(error) = game::browser::start().await {
            game::browser::failure(&format!("Chromium Rust startup failed: {error}"));
        }
    });
}
