//! What `project.json` holds, held to the format number it is written under: a field, a type
//! or an enum value that comes or goes without raising `VERSION` fails here.

use std::path::Path;

use core_engine::project::{Manifest, VERSION};

#[path = "manifest_shape/tracer.rs"]
mod tracer;

/// Set to write the shape down anew, once `VERSION` is raised.
const BLESS: &str = "ENCRUST_BLESS_MANIFEST";

/// The format number the shape in `text` was written down under.
fn format_of(text: &str) -> Option<u32> {
    text.lines().next()?.strip_prefix("format ")?.parse().ok()
}

#[test]
fn what_a_project_holds_changes_only_with_its_format() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/manifest_shape/shape.txt");
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    let shape = tracer::shape_of::<Manifest>().expect("every type of the manifest is traced");
    let now = format!("format {VERSION}\n{}\n", shape.join("\n"));
    if now.lines().eq(kept.lines()) {
        return;
    }
    let (new, old): (Vec<&str>, Vec<&str>) = (now.lines().collect(), kept.lines().collect());
    let added: Vec<_> = new.iter().filter(|line| !old.contains(line)).collect();
    let gone: Vec<_> = old.iter().filter(|line| !new.contains(line)).collect();
    assert!(
        format_of(&kept) != Some(VERSION),
        "project.json changed and format {VERSION} did not: raise VERSION in \
         project/header.rs, and MIN_READER where docs/formats/encrust-project.md says so.\n\
         added: {added:#?}\ngone: {gone:#?}"
    );
    assert!(
        std::env::var_os(BLESS).is_some(),
        "format {VERSION} is new: run this test once with {BLESS}=1 and commit {}",
        path.display()
    );
    std::fs::write(&path, now).expect("the crate's tests are writable");
}
