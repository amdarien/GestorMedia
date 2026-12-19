#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    fluxair_update::start("media", env!("CARGO_PKG_VERSION"), "GestorMedia · Actualización");
    gestormedia_app_lib::run()
}
