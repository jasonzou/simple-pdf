//! TinyReader: a simplified PDF reader derived from PdfCraft.
//!
//! Usage: `tiny-reader [options] [files…]` (`-h` / `--help` prints a short version of this).
//! `--control <PORT>` enables the UI control channel, as in PdfCraft.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::cell::Cell;
use std::rc::Rc;

use pdfcraft_ui_egui::{PdfCraftApp, i18n::Lang};

/// Freedesktop app id.
const APP_ID: &str = "ai.storyteller.tiny-reader";

/// What `-h` / `--help` prints.
const USAGE: &str = "\
Usage: tiny-reader [options] [files…]

Opens the files in the TinyReader app.

Options:
  --control <PORT>            enable the UI control channel on 127.0.0.1:<PORT> (0: a free port)
  --control-token <TOKEN>     the control channel's token (or --control-token-file <FILE>)
  --new-window                open a window of its own
  --page N, --zoom 150, --layout continuous, --theme dark, …
                              view settings applied once the files are open
  -h, --help                  print this and exit
  --version                   print the version and exit

To inspect, convert or edit PDFs from a script, use pdfcraft-cli (pdfcraft-cli --help).";

fn main() -> eframe::Result {
    // Before anything uses aws-lc: an `OPENSSL_ia32cap` naming a CPU feature this processor lacks
    // would stop it, so the app runs again without it (#2916, `crypto_env`).
    if let Some(code) = pdfcraft_platform::crypto_env::run_without_cpu_override() {
        std::process::exit(code);
    }
    pdfcraft_engine::sign::init_crypto();

    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.iter().any(|a| a == "--version") {
        return print_and_exit(&format!("tiny-reader {}", pdfcraft_engine::build_info::version()));
    }
    if argv.iter().any(|a| a == "-h" || a == "--help") {
        return print_and_exit(USAGE);
    }

    // First, so the panic hook and every start-up warning are recorded.
    let logger = craft::platform::logs::install(craft::platform::logs::LogNames::new("tiny-reader"));
    if let Some(value) = pdfcraft_platform::crypto_env::dropped() {
        let name = pdfcraft_platform::crypto_env::IA32CAP;
        log::warn!("{name} was set to {value}; TinyReader started again without it");
    }
    std::panic::set_hook(Box::new(|info| {
        let report = format!("internal error: {info}");
        if log::log_enabled!(log::Level::Error) {
            log::error!("{report}");
        } else {
            let _ = std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("tiny-reader: {report}\n"));
        }
    }));

    let parsed = parse_args(&argv);
    let control = match control_options(parsed.control_port, parsed.control_token, parsed.control_token_file) {
        Ok(control) => control,
        Err(message) => usage_error(&message),
    };

    // The log file stays in the data folder; opened after the arguments (so `--version` leaves no
    // file behind).
    if let Some(logger) = logger {
        let data_dir = pdfcraft_ui_egui::settings::resolution().dir.clone().or_else(|| eframe::storage_dir("TinyReader"));
        if let Some(dir) = data_dir {
            match logger.attach_dir(&dir.join("logs")) {
                Ok(path) => log::info!("TinyReader {}, log file {}", pdfcraft_engine::build_info::version(), path.display()),
                Err(e) => log::warn!("no log file: {e}"),
            }
        }
    }

    let lang = startup_lang(&parsed.options);
    let frame =
        craft::window::policy::decide_for(craft::window::Prefix::new("TINYREADER"), craft::window::policy::Backend::from_env(), Default::default());
    let launch = Launch { files: parsed.files, options: parsed.options, control, frame, lang };
    let started = Rc::new(Cell::new(false));
    eframe::run_native("TinyReader", native_options(launch.integrated()), app_creator(launch, Rc::clone(&started)))
}

/// What the command line asked for, kept so a second run can start the same way.
#[derive(Clone)]
struct Launch {
    files: Vec<String>,
    options: Vec<(String, String)>,
    control: Option<(u16, String)>,
    frame: craft::window::policy::Decision,
    lang: Lang,
}

impl Launch {
    /// Whether the app's bar is the title bar.
    fn integrated(&self) -> bool {
        !matches!(self.frame.frame, craft::window::policy::Frame::Native)
    }
}

/// Parsed command-line arguments.
struct ParsedArgs {
    files: Vec<String>,
    options: Vec<(String, String)>,
    control_port: Option<String>,
    control_token: Option<String>,
    control_token_file: Option<String>,
}

/// Parse command-line arguments into files, view options, and control channel settings.
fn parse_args(argv: &[String]) -> ParsedArgs {
    let mut files = Vec::new();
    let mut options = Vec::new();
    let mut control_port = None;
    let mut control_token = None;
    let mut control_token_file = None;
    let mut args = argv.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--control" => control_port = args.next().cloned(),
            "--control-token" => control_token = args.next().cloned(),
            "--control-token-file" => control_token_file = args.next().cloned(),
            "--version" | "-h" | "--help" | "--new-window" => {}
            flag if flag.starts_with("--") => {
                let value = args.next().cloned().unwrap_or_default();
                options.push((flag.trim_start_matches("--").to_string(), value));
            }
            _ => files.push(arg.clone()),
        }
    }
    ParsedArgs { files, options, control_port, control_token, control_token_file }
}

/// The language the interface starts in: the last valid `--language`, else the system's.
fn startup_lang(options: &[(String, String)]) -> Lang {
    use pdfcraft_ui_egui::i18n::{AUTO, Lang, normalize_pref};
    let given = options.iter().rev().filter(|(key, _)| key == "language").find_map(|(_, value)| normalize_pref(value));
    Lang::from_pref(given.unwrap_or(AUTO))
}

/// The control server's port and token from `--control <PORT>`, `--control-token`,
/// `--control-token-file` and their `PDFCRAFT_CONTROL_*` variables; `None` leaves the server off.
fn control_options(port: Option<String>, token: Option<String>, token_file: Option<String>) -> Result<Option<(u16, String)>, String> {
    use craft::automation::args::{ControlOptions, EnvNames, FlagNames, OptionsError, Source, Sources, control_port};
    let names = EnvNames::for_app("PDFCRAFT");
    let flags = FlagNames::default();
    let port = match port {
        Some(value) => Some(control_port(&value).map_err(|_| OptionsError::NotAPort { value, shown: format!("{} <PORT>", flags.port) }.to_string())?),
        None => None,
    };
    let given = ControlOptions {
        sources: Sources {
            port: port.map(|_| Source::Flag),
            token: token.as_ref().map(|_| Source::Flag),
            token_file: token_file.as_ref().map(|_| Source::Flag),
        },
        port,
        token,
        token_file: token_file.map(std::path::PathBuf::from),
    };
    let options = ControlOptions::resolve(given, &names).map_err(|e| e.to_string())?;
    options.check(&flags, &names).map_err(|e| e.to_string())?;
    let Some(port) = options.port else { return Ok(None) };
    if options.token.is_none() && options.token_file.is_none() {
        return Err(format!(
            "the argument '{} <PORT>' needs '{} <TOKEN>' or '{} <FILE>' (or {} or {})",
            flags.port, flags.token, flags.token_file, names.token, names.token_file
        ));
    }
    let token = options.server_token().map_err(|e| e.to_string())?;
    let _ = std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("tiny-reader: {}\n", options.token_notice(&token)));
    Ok(Some((port, token)))
}

/// A bad command line: say why as clap would, and exit with the usage status.
fn usage_error(message: &str) -> ! {
    let _ = std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("error: {message}\n\nFor more information, try '--help'.\n"));
    std::process::exit(craft::automation::args::USAGE_EXIT_CODE)
}

fn native_options(integrated: bool) -> eframe::NativeOptions {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("TinyReader")
        .with_inner_size([960.0, 640.0])
        .with_min_inner_size(pdfcraft_ui_egui::MIN_WINDOW_SIZE)
        .with_drag_and_drop(true)
        .with_app_id(APP_ID);
    if integrated {
        viewport = if cfg!(target_os = "macos") {
            viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false)
        } else {
            viewport.with_decorations(false)
        };
    }
    eframe::NativeOptions { viewport, renderer: eframe::Renderer::Wgpu, system_font_fallback: false, ..Default::default() }
}

/// Installs the framework runtime on eframe's context, with the root window's frame and the
/// interface fonts of `lang`.
fn install_runtime(cc: &eframe::CreationContext<'_>, frame: craft::window::policy::Decision, lang: Lang) -> Result<(), String> {
    use craft::host::target::{Backend, ShellInfo};
    use craft::ui::InstallSpec;
    use craft::window::system::SystemWindows;
    let ctx = cc.egui_ctx.clone();
    let system = craft::ui::runtime::env::SystemReader::start(move || ctx.request_repaint());
    let spec = InstallSpec::new(ShellInfo::default().backend(Backend::from_env()), std::sync::Arc::new(SystemWindows))
        .system(system)
        .app_id(APP_ID)
        .frame(frame);
    craft::ui::shell::embed::install(&cc.egui_ctx, spec, &pdfcraft_ui_egui::fonts::ui_fonts(lang))
        .map(drop)
        .map_err(|error| format!("the runtime could not be installed: {error}"))
}

/// Build the [`eframe::AppCreator`] closure that initializes [`PdfCraftApp`] once the window and renderer are ready.
fn app_creator(launch: Launch, started: Rc<Cell<bool>>) -> eframe::AppCreator<'static> {
    let Launch { files, options, control, frame, lang } = launch;
    Box::new(move |cc| {
        started.set(true);
        install_runtime(cc, frame, lang)?;
        let ctx = cc.egui_ctx.clone();
        let wake = craft::host::Wake::new(move || ctx.request_repaint());
        let intake = craft::platform::open::FileIntake::new(wake).0;
        let mut app = PdfCraftApp::with_intake(&cc.egui_ctx, intake);
        app.units = pdfcraft_ui_egui::units::Unit::system();
        let settings = pdfcraft_ui_egui::settings::open();
        app.apply_settings(settings.get());
        app.attach_settings(settings);
        // TinyReader is a reader: no tools panel and no Home/startup page.
        app.mode = pdfcraft_ui_egui::Mode::Read;
        app.default_mode = pdfcraft_ui_egui::Mode::Read;
        app.right_panel_closed = true;
        app.welcome_message = Some("Welcome to TinyReader - Simplified from PdfCraft".to_string());
        app.reader_only = true;
        // `--control` was asked for: carrying on without the server would leave a script driving
        // nothing, so a port that can't be listened on stops the launch before any document opens.
        if let Some((port, token)) = &control {
            let host = craft::ui::runtime::windows::WindowHost::of(&cc.egui_ctx);
            let (requests, listening) =
                craft::automation::server::listen(*port, token.clone(), host).map_err(|e| format!("--control {port}: {e}"))?;
            app.attach_control(craft::automation::ControlChannel::new(requests), Some(listening));
        }
        app.ocr_verify.dictionary_dir = pdfcraft_ui_egui::settings::dictionary_dir();
        // Open the files named on the command line.
        for path in &files {
            app.open_path(path);
        }
        // Apply view options (--page, --zoom, --layout, …).
        for (k, v) in &options {
            if let Err(e) = app.set_option(&cc.egui_ctx, k, v) {
                log::warn!("--{k} {v}: {e}");
            }
        }
        app.startup_time = Some(std::time::Instant::now());
        Ok(Box::new(app))
    })
}

/// Print `text` for `--help` and `--version`. `println!` would panic on a full or closed
/// standard output; this exits normally instead.
fn print_and_exit(text: &str) -> eframe::Result {
    use std::io::Write;
    let _ = writeln!(std::io::stdout().lock(), "{text}");
    Ok(())
}
