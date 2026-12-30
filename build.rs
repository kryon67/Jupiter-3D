//! Puts the interface font (Oxanium) where theme.rs reads it.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=assets/fonts");
    let out = env::var("OUT_DIR").unwrap();
    let use_ = ["assets/fonts/Oxanium-Medium.ttf", "assets/fonts/Oxanium-Bold.ttf"];
    fs::copy(use_[0], Path::new(&out).join("ui.ttf")).unwrap();
    fs::copy(use_[1], Path::new(&out).join("uib.ttf")).unwrap();
}
