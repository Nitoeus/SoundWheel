#![windows_subsystem = "windows"]
//! SoundWheel: a soundboard with a radial wheel for games.

mod engine;
mod start;
mod tray_menu;
mod ui;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    start::run(&args)
}
