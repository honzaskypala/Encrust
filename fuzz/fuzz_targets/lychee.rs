//! A Lychee scene: the index, the plate under its key, and what a project makes of them. A target
//! of its own because the header sends a mutated `.encrust` past it.
#![no_main]

use std::io::Cursor;

use core_engine::project::read_with;
use libfuzzer_sys::fuzz_target;

/// The model a scene without meshes finds under whatever name it gives.
const MODEL: &[u8] = include_bytes!("../../crates/scene-lychee/tests/fixtures/open-cube.obj");

fuzz_target!(|data: &[u8]| {
    let _ = read_with(Cursor::new(data), &|_| Some(MODEL.to_vec()));
});
