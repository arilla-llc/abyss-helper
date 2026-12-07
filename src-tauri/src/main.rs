// Без консольного окна в release-сборке под Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    abyss_helper_lib::run()
}
