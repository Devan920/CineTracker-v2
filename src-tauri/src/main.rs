// Prevents an extra console window on Windows local preview release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    cinetracker_lib::run()
}
