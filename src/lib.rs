//! LoomTrak: a dual-engine retro tracker (XM + ProTracker MOD) written in Rust.

pub mod audio;
pub mod demo;
pub mod engine;
pub mod error;
pub mod midi;
pub mod model;
pub mod modfile;
pub mod project;
pub mod starter;
pub mod synth;
pub mod time;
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
    let mut m = load_module_bytes(&data).map_err(|e| match e {
        Ft2Error::Format(msg) if msg == NOT_A_MODULE => {
            Ft2Error::Format(format!("{}: {NOT_A_MODULE}", path.display()))
        }
        other => other,
    })?;
    m.path = Some(path.to_path_buf());
    Ok(m)
}

const NOT_A_MODULE: &str = "not an XM or MOD module";

/// Parse an XM, MOD or native LoomTrak project from memory (used by the
/// browser build, where modules arrive as dropped/picked file bytes).
pub fn load_module_bytes(data: &[u8]) -> Result<Module> {
    let mut m = if project::is_project_data(data) {
        project::parse_project(data)?
    } else if data.len() >= 17 && &data[0..17] == b"Extended Module: " {
        xm::parse_xm(data)?
    } else if data.len() >= 1084 {
        modfile::parse_mod(data)?
    } else {
        return Err(Ft2Error::Format(NOT_A_MODULE.into()));
    };
    m.modified = false;
    Ok(m)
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
