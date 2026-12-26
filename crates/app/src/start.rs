//! Starts the app: command line, single instance, settings, window.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use eframe::egui;
use soundwheel_core::store::SettingsStore;
use soundwheel_core::{importer, logger};
use soundwheel_platform::hidden_start::HiddenStart;
use soundwheel_platform::instance::{SingleInstance, close_running};
use soundwheel_platform::mic_module::{self, Command};
use soundwheel_platform::window_frame::WindowFrame;
use soundwheel_platform::{raw_input, startup, update};

use crate::engine::{Engine, apply_language};
use crate::tray_menu;
use crate::ui::App;

const LOGO: &[u8] = include_bytes!("../../../assets/logo.png");
/// Overrides the data folder, for tests and for a fully portable setup.
const DATA_DIR_VARIABLE: &str = "SOUNDWHEEL_DATA_DIR";
const DATA_FOLDER: &str = "SoundWheel";
/// Used before version 1.0. Settings contain full paths, so an existing folder stays in use.
const FORMER_DATA_FOLDER: &str = "SoundWheel 2";
const OLD_DATA_FOLDER: &str = "SoundWheel Lite";
/// Closes the running copy; used by the setup program.
const QUIT_ARGUMENT: &str = "--quit";
const QUIT_WAIT: Duration = Duration::from_secs(10);

fn roaming(folder: &str) -> PathBuf {
    std::env::var_os("APPDATA")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(folder)
}

fn default_data_dir() -> PathBuf {
    let former = roaming(FORMER_DATA_FOLDER);
    if SettingsStore::new(former.clone()).exists() {
        former
    } else {
        roaming(DATA_FOLDER)
    }
}

fn custom_data_dir() -> Option<PathBuf> {
    std::env::var_os(DATA_DIR_VARIABLE)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Copies with their own data folder may run next to each other.
fn instance_name(data_dir: &std::path::Path) -> String {
    if custom_data_dir().is_none() {
        return "SoundWheel2".to_owned();
    }
    let safe = |c: char| if c.is_alphanumeric() { c } else { '_' };
    format!(
        "SoundWheel2.{}",
        data_dir
            .to_string_lossy()
            .chars()
            .map(safe)
            .collect::<String>()
    )
}

pub fn run(args: &[String]) -> ExitCode {
    let data_dir = custom_data_dir().unwrap_or_else(default_data_dir);
    logger::init(&data_dir);
    if let Some(command) = Command::parse(args) {
        return ExitCode::from(mic_module::execute(&command) as u8);
    }
    let has = |name: &str| args.iter().any(|a| a == name);
    let name = instance_name(&data_dir);
    if has(QUIT_ARGUMENT) {
        return match close_running(&name, QUIT_WAIT) {
            Ok(true) => ExitCode::SUCCESS,
            _ => ExitCode::FAILURE,
        };
    }
    let instance = match SingleInstance::acquire(&name) {
        Ok(Some(instance)) => instance,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            log::error!("Instance check failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    log::info!("SoundWheel {} started", soundwheel_core::version::CURRENT);
    update::clean_up();
    startup::refresh_path();

    let engine = Engine::start(open_store(data_dir));
    let (for_show, for_quit) = (engine.clone(), engine.clone());
    instance.listen(move || for_show.show_window(), move || for_quit.quit());
    tray_menu::start(&engine);

    let result = run_window(&engine, has(startup::AUTOSTART_ARGUMENT));
    engine.shut_down();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("The window could not be opened: {e}");
            ExitCode::FAILURE
        }
    }
}

/// On the first start, settings and sounds of the C# version are taken over. Its own files
/// are not changed.
fn open_store(data_dir: PathBuf) -> SettingsStore {
    let store = SettingsStore::new(data_dir);
    let old = SettingsStore::new(roaming(OLD_DATA_FOLDER));
    if store.exists() || custom_data_dir().is_some() || !old.exists() {
        return store;
    }
    let mut settings = old.load();
    apply_language(&settings);
    let copied = importer::import_all(&mut settings, store.directory());
    log::info!("Took over the settings of the old version ({copied} files)");
    if let Err(e) = store.save(&settings) {
        log::error!("Settings could not be saved: {e}");
    }
    store
}

fn run_window(engine: &std::sync::Arc<Engine>, hidden: bool) -> eframe::Result {
    const TITLE: &str = "SoundWheel";
    let icon = eframe::icon_data::from_png_bytes(LOGO).unwrap_or_default();
    let viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([1060.0, 700.0])
        .with_min_inner_size([720.0, 480.0])
        .with_icon(icon.clone());
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let engine = engine.clone();
    let create = move |cc: &eframe::CreationContext| {
        raw_input::release_devices();
        engine.set_dialog_owner(cc);
        if hidden {
            engine.set_hidden_start(HiddenStart::cloak(TITLE));
        }
        let frame = WindowFrame::find(TITLE);
        let app = App::new(&cc.egui_ctx, engine, &icon, frame, hidden);
        Ok(Box::new(app) as Box<dyn eframe::App>)
    };
    eframe::run_native(TITLE, options, Box::new(create))
}
