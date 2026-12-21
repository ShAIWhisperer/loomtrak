//! LoomTrak: a dual-engine retro tracker (XM + ProTracker MOD) written in Rust.

pub mod audio;
pub mod chipsynth;
pub mod demo;
pub mod engine;
pub mod error;
pub mod midi;
pub mod model;
pub mod modfile;
pub mod project;
pub mod starter;
pub mod synth;
pub mod ui;
pub mod wav;
pub mod wavexport;
pub mod xm;

use std::path::Path;

use error::{Ft2Error, Result};
use model::Module;

/// Load an XM, MOD or native LoomTrak project module, sniffing the file content
/// rather than trusting only the extension.
pub fn load_module(path: &Path) -> Result<Module> {
    let data = std::fs::read(path)?;
    if project::is_project_data(&data) {
        let mut m = project::parse_project(&data)?;
        m.path = Some(path.to_path_buf());
        m.modified = false;
        return Ok(m);
    }
    if data.len() >= 17 && &data[0..17] == b"Extended Module: " {
        let mut m = xm::parse_xm(&data)?;
        m.path = Some(path.to_path_buf());
        m.modified = false;
        return Ok(m);
    }
    if data.len() >= 1084 {
        let mut m = modfile::parse_mod(&data)?;
        m.path = Some(path.to_path_buf());
        m.modified = false;
        return Ok(m);
    }
    Err(Ft2Error::Format(format!(
        "{}: not an XM or MOD module",
        path.display()
    )))
}

/// Save a module as standard XM. Any Song Arranger lane overrides are
/// flattened into full patterns/orders first (use `project::write_project` to
/// keep the non-destructive arranger layer).
pub fn save_module(path: &Path, module: &Module) -> Result<()> {
    let flat = module
        .flatten_arrangement()
        .map_err(Ft2Error::Unsupported)?;
    xm::save_xm(path, &flat)
}
