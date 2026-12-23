//! A Chitubox project: the table, the meshes and the support bodies, and the trees joined of them. A
//! target of its own because its magic sends a mutated `.encrust` past it.
#![no_main]

use std::io::Cursor;

use core_engine::project::read_from;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = read_from(Cursor::new(data));
});
