//! Titik masuk executable Arunika tanpa jendela konsol di build release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Menjalankan aplikasi.
fn main() {
    arunikaLib::run()
}
