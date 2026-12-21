// Windows release builds are a GUI app: no console window opens beside it (debug builds keep
// theirs, for the log).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    kizuna_desktop::run();
}
