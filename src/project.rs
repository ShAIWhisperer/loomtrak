//! Native LoomTrak project container (`.loomtrak`).
//!
//! A project embeds a standard XM image (all patterns, samples and instruments)
//! plus the non-destructive Song Arranger lane matrix that XM/MOD cannot store.
//! Files remain self-contained: nothing else is needed to reopen a project.
//!
//! Optional extension chunks may follow the XM image (`tag[4] + u32 length +
//! payload`). Readers skip unknown chunks, and older LoomTrak builds ignore
//! everything after the XM image, so chunks never break compatibility.
//! Chunks today: `MSFX` (master FX rack settings) and `SYNT` (live synth
//! instrument patches). Synth instruments are also bounced to a sample in the
//! embedded XM image, so older builds and XM players still hear them.

use std::fs;
use std::path::Path;

use crate::engine::master_fx::MasterFxSettings;
use crate::error::{format_err, Result};
use crate::livesynth::{self, SynthPatch};
use crate::model::*;
use crate::xm;

/// Extension chunk holding [`MasterFxSettings`].
const CHUNK_MASTER_FX: &[u8; 4] = b"MSFX";
/// Extension chunk holding live synth instrument patches:
/// `version u8 (1), count u8, count x { instrument index u8 (0-based),
/// engine u8, patch version u8, payload length u8, payload }`.
const CHUNK_SYNTH: &[u8; 4] = b"SYNT";
const SYNTH_CHUNK_VERSION: u8 = 1;

const MAGIC: &[u8; 16] = b"LOOMTRAK-PROJECT";
const VERSION: u32 = 1;

pub fn is_project_data(data: &[u8]) -> bool {
    data.len() >= MAGIC.len() && &data[..MAGIC.len()] == MAGIC
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn read_u32(data: &[u8], pos: &mut usize) -> Result<u32> {
    if *pos + 4 > data.len() {
        return format_err("truncated LoomTrak project");
    }
    let v = u32::from_le_bytes(data[*pos..*pos + 4].try_into().unwrap());
    *pos += 4;
    Ok(v)
}

fn read_u16(data: &[u8], pos: &mut usize) -> Result<u16> {
    if *pos + 2 > data.len() {
        return format_err("truncated LoomTrak project");
    }
    let v = u16::from_le_bytes(data[*pos..*pos + 2].try_into().unwrap());
    *pos += 2;
    Ok(v)
}

pub fn encode_project(module: &Module) -> Result<Vec<u8>> {
    encode_project_with_fx(module, None)
}

/// Encode a project, optionally appending the master FX rack settings.
pub fn encode_project_with_fx(
    module: &Module,
    master_fx: Option<&MasterFxSettings>,
) -> Result<Vec<u8>> {
    // Synth instruments go into the XM image as bounced samples (so older
    // builds still play something) and into the SYNT chunk as patches.
    let (xm_module, _) = livesynth::bounce_synth_instruments(module, false);
    let xm_bytes = xm::write_xm(&xm_module)?;
    let mut out = Vec::with_capacity(64 + xm_bytes.len());
    out.extend_from_slice(MAGIC);
    push_u32(&mut out, VERSION);
    push_u32(&mut out, xm_bytes.len() as u32);
    match &module.arranger {
        Some(arr) if module.has_arranger_overrides() => {
            out.push(1);
            let slots = arr.slots.len().min(MAX_ORDERS);
            let channels = module.channels.clamp(1, MAX_CHANNELS);
            push_u32(&mut out, slots as u32);
            push_u32(&mut out, channels as u32);
            for slot in 0..slots {
                for ch in 0..channels {
                    let lane = arr
                        .slots
                        .get(slot)
                        .and_then(|l| l.get(ch))
                        .copied()
                        .unwrap_or(LaneRef::Primary);
                    match lane {
                        LaneRef::Primary => out.push(0),
                        LaneRef::Off => out.push(1),
                        LaneRef::Pattern(p) => {
                            out.push(2);
                            out.extend_from_slice(&p.to_le_bytes());
                        }
                    }
                }
            }
        }
        _ => out.push(0),
    }
    out.extend_from_slice(&xm_bytes);
    if let Some(fx) = master_fx {
        let payload = fx.to_bytes();
        out.extend_from_slice(CHUNK_MASTER_FX);
        push_u32(&mut out, payload.len() as u32);
        out.extend_from_slice(&payload);
    }
    if let Some(payload) = synth_chunk_payload(module) {
        out.extend_from_slice(CHUNK_SYNTH);
        push_u32(&mut out, payload.len() as u32);
        out.extend_from_slice(&payload);
    }
    Ok(out)
}

fn synth_chunk_payload(module: &Module) -> Option<Vec<u8>> {
    let entries: Vec<(usize, SynthPatch)> = module
        .instruments
        .iter()
        .enumerate()
        .filter_map(|(i, ins)| ins.synth.map(|p| (i, p)))
        .take(255)
        .collect();
    if entries.is_empty() {
        return None;
    }
    let mut out = vec![SYNTH_CHUNK_VERSION, entries.len() as u8];
    for (i, patch) in entries {
        out.push(i as u8);
        out.extend_from_slice(&patch.to_bytes());
    }
    Some(out)
}

/// Decode a `SYNT` payload into `(instrument index, patch)` pairs. Unknown
/// engines are skipped; damaged data stops parsing.
fn parse_synth_chunk(payload: &[u8]) -> Vec<(usize, SynthPatch)> {
    let mut out = Vec::new();
    if payload.len() < 2 || payload[0] != SYNTH_CHUNK_VERSION {
        return out;
    }
    let count = payload[1] as usize;
    let mut pos = 2;
    for _ in 0..count {
        if pos >= payload.len() {
            break;
        }
        let idx = payload[pos] as usize;
        pos += 1;
        let Some((patch, used)) = SynthPatch::from_bytes(&payload[pos..]) else {
            break;
        };
        pos += used;
        if let Some(patch) = patch {
            out.push((idx, patch));
        }
    }
    out
}

/// Payload of the first extension chunk with `tag`, if present and intact.
fn find_chunk<'a>(data: &'a [u8], layout: &ProjectLayout, tag: &[u8; 4]) -> Option<&'a [u8]> {
    let mut pos = layout.xm_start + layout.xm_len;
    while pos + 8 <= data.len() {
        let len = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().ok()?) as usize;
        let start = pos + 8;
        let end = start.checked_add(len)?;
        if end > data.len() {
            return None;
        }
        if &data[pos..pos + 4] == tag {
            return Some(&data[start..end]);
        }
        pos = end;
    }
    None
}

/// Header layout of a project: arranger lanes plus the XM image location.
struct ProjectLayout {
    arranger: Option<Arranger>,
    xm_start: usize,
    xm_len: usize,
}

fn parse_layout(data: &[u8]) -> Result<ProjectLayout> {
    if !is_project_data(data) {
        return format_err("not a LoomTrak project file");
    }
    let mut pos = MAGIC.len();
    let version = read_u32(data, &mut pos)?;
    if version != VERSION {
        return format_err(format!(
            "unsupported LoomTrak project version {version} (expected {VERSION})"
        ));
    }
    let xm_len = read_u32(data, &mut pos)? as usize;
    if pos >= data.len() {
        return format_err("truncated LoomTrak project metadata");
    }
    let arranger_present = data[pos];
    pos += 1;
    let mut arranger: Option<Arranger> = None;
    if arranger_present != 0 {
        let slots = read_u32(data, &mut pos)? as usize;
        let channels = read_u32(data, &mut pos)? as usize;
        if slots > MAX_ORDERS || channels > MAX_CHANNELS {
            return format_err("LoomTrak project arranger exceeds tracker limits");
        }
        let mut lanes = Vec::with_capacity(slots);
        for _ in 0..slots {
            let mut row = Vec::with_capacity(channels);
            for _ in 0..channels {
                if pos >= data.len() {
                    return format_err("truncated LoomTrak project arranger lanes");
                }
                let tag = data[pos];
                pos += 1;
                let lane = match tag {
                    0 => LaneRef::Primary,
                    1 => LaneRef::Off,
                    2 => LaneRef::Pattern(read_u16(data, &mut pos)?),
                    _ => return format_err(format!("invalid arranger lane tag {tag}")),
                };
                row.push(lane);
            }
            lanes.push(row);
        }
        arranger = Some(Arranger { slots: lanes });
    }
    if pos + xm_len > data.len() {
        return format_err("truncated LoomTrak project module data");
    }
    Ok(ProjectLayout {
        arranger,
        xm_start: pos,
        xm_len,
    })
}

pub fn parse_project(data: &[u8]) -> Result<Module> {
    let layout = parse_layout(data)?;
    let mut module = xm::parse_xm(&data[layout.xm_start..layout.xm_start + layout.xm_len])?;
    if let Some(payload) = find_chunk(data, &layout, CHUNK_SYNTH) {
        for (idx, patch) in parse_synth_chunk(payload) {
            if let Some(ins) = module.instruments.get_mut(idx) {
                // Drop the compatibility bounce: the live synth plays.
                ins.samples.clear();
                ins.sample_map = [0; 96];
                ins.synth = Some(patch);
            }
        }
    }
    module.arranger = layout.arranger;
    module.sanitize();
    Ok(module)
}

/// Master FX rack settings stored in a project, if any. Projects saved
/// before the rack existed (or without the chunk) return `None`.
pub fn parse_project_master_fx(data: &[u8]) -> Option<MasterFxSettings> {
    let layout = parse_layout(data).ok()?;
    MasterFxSettings::from_bytes(find_chunk(data, &layout, CHUNK_MASTER_FX)?)
}

/// Read only the master FX chunk of a project file on disk.
pub fn read_project_master_fx(path: &Path) -> Option<MasterFxSettings> {
    let data = fs::read(path).ok()?;
    if !is_project_data(&data) {
        return None;
    }
    parse_project_master_fx(&data)
}

pub fn write_project(path: &Path, module: &Module) -> Result<()> {
    write_project_with_fx(path, module, None)
}

/// Write a project file including the master FX rack settings.
pub fn write_project_with_fx(
    path: &Path,
    module: &Module,
    master_fx: Option<&MasterFxSettings>,
) -> Result<()> {
    let bytes = encode_project_with_fx(module, master_fx)?;
    fs::write(path, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Module, Pattern};

    #[test]
    fn project_roundtrip_preserves_arranger() {
        let mut m = Module::new(4);
        m.name = "Arranger Test".into();
        m.patterns.push(Pattern::new(64, 4));
        m.orders = vec![0, 1];
        m.set_lane_ref(0, 2, LaneRef::Pattern(1));
        m.set_lane_ref(1, 0, LaneRef::Off);
        assert_eq!(m.arranger_override_count(), 2);
        let bytes = encode_project(&m).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.name, "Arranger Test");
        assert_eq!(loaded.orders, vec![0, 1]);
        assert_eq!(loaded.lane_ref(0, 2), LaneRef::Pattern(1));
        assert_eq!(loaded.lane_ref(1, 0), LaneRef::Off);
        assert_eq!(loaded.lane_ref(0, 0), LaneRef::Primary);
        assert_eq!(loaded.arranger_override_count(), 2);
    }

    #[test]
    fn project_master_fx_chunk_roundtrips_and_old_files_still_load() {
        use crate::engine::master_fx::FxPreset;
        let mut m = Module::new(4);
        m.name = "FX Test".into();
        m.set_lane_ref(0, 1, LaneRef::Off);
        // Old-style project: no chunk, loads exactly as before.
        let old = encode_project(&m).unwrap();
        assert_eq!(parse_project_master_fx(&old), None);
        assert_eq!(parse_project(&old).unwrap().name, "FX Test");
        // New project carries the rack after the XM image.
        let fx = FxPreset::DubDelay.settings();
        let bytes = encode_project_with_fx(&m, Some(&fx)).unwrap();
        assert_eq!(bytes.len(), old.len() + 8 + fx.to_bytes().len());
        assert_eq!(&bytes[..old.len()], &old[..]);
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.name, "FX Test");
        assert_eq!(loaded.lane_ref(0, 1), LaneRef::Off);
        assert_eq!(parse_project_master_fx(&bytes), Some(fx));
        // Unknown chunks before it are skipped; truncated chunks are ignored.
        let mut with_unknown = old.clone();
        with_unknown.extend_from_slice(b"ZZZZ");
        with_unknown.extend_from_slice(&3u32.to_le_bytes());
        with_unknown.extend_from_slice(&[1, 2, 3]);
        with_unknown.extend_from_slice(&bytes[old.len()..]);
        assert_eq!(parse_project_master_fx(&with_unknown), Some(fx));
        assert!(parse_project(&with_unknown).is_ok());
        let truncated = &bytes[..bytes.len() - 3];
        assert_eq!(parse_project_master_fx(truncated), None);
        assert!(parse_project(truncated).is_ok());
    }

    #[test]
    fn project_synth_chunk_roundtrips_and_xm_image_carries_a_bounce() {
        use crate::engine::master_fx::FxPreset;
        use crate::livesynth::{AcidParams, AcidPreset, SynthPatch};
        let mut m = Module::new(4);
        m.name = "Acid".into();
        let patch = SynthPatch::Acid(AcidParams {
            cutoff: 0x33,
            ..AcidPreset::Dub.params()
        });
        m.instruments[2].name = "ACID-1".into();
        m.instruments[2].synth = Some(patch);
        m.patterns[0].set(
            0,
            0,
            4,
            Cell {
                note: 37,
                instrument: 3,
                effect: FX_SYNTH_CUTOFF,
                param: 0x80,
                ..Cell::default()
            },
        );
        let fx = FxPreset::DubDelay.settings();
        let bytes = encode_project_with_fx(&m, Some(&fx)).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.instruments[2].synth, Some(patch));
        assert!(
            loaded.instruments[2].samples.is_empty(),
            "bounce dropped on load"
        );
        assert_eq!(loaded.instruments[2].name, "ACID-1");
        assert_eq!(loaded.patterns[0].get(0, 0, 4).effect, FX_SYNTH_CUTOFF);
        assert_eq!(parse_project_master_fx(&bytes), Some(fx));
        assert!(loaded.instruments[0].synth.is_none());
        // Older readers only see the XM image: the instrument has a sample.
        let layout = parse_layout(&bytes).unwrap();
        let xm_only =
            xm::parse_xm(&bytes[layout.xm_start..layout.xm_start + layout.xm_len]).unwrap();
        assert!(xm_only.instruments[2].synth.is_none());
        assert!(xm_only.instruments[2].has_samples());
        // Unknown engine entries are skipped, the rest still load.
        let mut payload = vec![1u8, 2, 5, 77, 1, 2, 0xAA, 0xBB];
        payload.push(2);
        payload.extend_from_slice(&patch.to_bytes());
        let parsed = parse_synth_chunk(&payload);
        assert_eq!(parsed, vec![(2, patch)]);
    }

    #[test]
    fn project_rejects_bad_magic_and_version() {
        assert!(parse_project(b"not a project").is_err());
        let mut m = Module::new(4);
        m.set_lane_ref(0, 1, LaneRef::Off);
        let mut bytes = encode_project(&m).unwrap();
        bytes[16] = 99; // corrupt version
        assert!(parse_project(&bytes).is_err());
    }
}
