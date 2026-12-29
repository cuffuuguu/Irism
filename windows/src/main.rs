#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(unsafe_op_in_unsafe_fn)]
#[cfg(not(windows))]
fn main() {
    eprintln!("Build the Windows shell on Windows, or use the portable irism-core crate.");
}
#[cfg(windows)]
include!("app.rs");
