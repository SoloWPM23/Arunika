// Mencegah jendela konsol tambahan di build release Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    arunikaLib::run()
}
