//! LoomTrak: a dual-engine retro tracker (XM + ProTracker MOD) written in Rust.
//! It also opens Scream Tracker 3 (S3M) and Impulse Tracker (IT) modules by
//! converting them into the XM-shaped song model.

pub mod audio;
pub mod beat;
pub mod chipsynth;
pub mod demo;
pub mod drumsynth;
pub mod engine;
pub mod error;
pub mod it;
pub mod livesynth;
pub mod midi;
pub mod model;
pub mod modfile;
pub mod project;
pub mod s3m;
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

/// Load an XM, MOD, S3M, IT or native LoomTrak project module, sniffing the
/// file content rather than trusting only the extension.
pub fn load_module(path: &Path) -> Result<Module> {
    load_module_with_notes(path).map(|(m, _)| m)
}

/// Like [`load_module`], but also returns notes about lossy conversions made
/// while importing S3M/IT modules (empty for XM, MOD and projects).
pub fn load_module_with_notes(path: &Path) -> Result<(Module, Vec<String>)> {
    let data = std::fs::read(path)?;
    let (mut m, notes) = parse_module_bytes(&data).map_err(|e| match e {
        Ft2Error::Format(msg) if msg == NOT_A_MODULE => Ft2Error::Format(format!(
            "{}: not an XM, MOD, S3M or IT module",
            path.display()
        )),
        other => other,
    })?;
    m.path = Some(path.to_path_buf());
    m.modified = false;
    Ok((m, notes))
}

const NOT_A_MODULE: &str = "not an XM, MOD, S3M or IT module";

/// Load a module of any supported format from memory (the browser build's
/// file picker and drag & drop), with the same import notes as files.
pub fn load_module_bytes_with_notes(data: &[u8]) -> Result<(Module, Vec<String>)> {
    let (mut m, notes) = parse_module_bytes(data)?;
    m.modified = false;
    Ok((m, notes))
}

/// Parse module bytes of any supported format (content sniffing).
pub fn parse_module_bytes(data: &[u8]) -> Result<(Module, Vec<String>)> {
    if project::is_project_data(data) {
        return Ok((project::parse_project(data)?, Vec::new()));
    }
    if data.len() >= 17 && &data[0..17] == b"Extended Module: " {
        return Ok((xm::parse_xm(data)?, Vec::new()));
    }
    if it::is_it_data(data) {
        return it::parse_it_with_notes(data);
    }
    if s3m::is_s3m_data(data) {
        return s3m::parse_s3m_with_notes(data);
    }
    if data.len() >= 1084 {
        return Ok((modfile::parse_mod(data)?, Vec::new()));
    }
    Err(Ft2Error::Format(NOT_A_MODULE.into()))
}

/// Source format of a module file, judged by its extension (used to decide
/// whether a quick save may overwrite it in place).
pub fn path_is_native_save_format(path: &Path) -> bool {
    path.extension()
        .map(|e| e.eq_ignore_ascii_case("xm") || e.eq_ignore_ascii_case("loomtrak"))
        .unwrap_or(false)
}

/// Save a module as standard XM. Any Song Arranger lane overrides are
/// flattened into full patterns/orders first (use `project::write_project` to
/// keep the non-destructive arranger layer).
pub fn save_module(path: &Path, module: &Module) -> Result<()> {
    save_module_with_report(path, module).map(|_| ())
}

/// Like [`save_module`], but live synth instruments (which plain XM cannot
/// store) are bounced to samples first; returns the converted instruments
/// as `"NN NAME"` labels for a status message.
pub fn save_module_with_report(path: &Path, module: &Module) -> Result<Vec<String>> {
    let flat = module
        .flatten_arrangement()
        .map_err(Ft2Error::Unsupported)?;
    let (flat, converted) = livesynth::bounce_synth_instruments(&flat, true);
    xm::save_xm(path, &flat)?;
    Ok(converted)
}
