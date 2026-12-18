// Jangan buka jendela konsol di Windows pada build rilis.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    yubinshift_desktop_lib::run();
}
