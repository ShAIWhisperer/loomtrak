//! Native LoomTrak project container (`.loomtrak`).
//!
//! A project embeds a standard XM image (all patterns, samples and instruments)
//! plus the non-destructive Song Arranger lane matrix that XM/MOD cannot store.
//! Files remain self-contained: nothing else is needed to reopen a project.

use std::fs;
use std::path::Path;

use crate::error::{format_err, Result};
use crate::model::*;
use crate::xm;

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
    let xm_bytes = xm::write_xm(module)?;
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
    Ok(out)
}

pub fn parse_project(data: &[u8]) -> Result<Module> {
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
    let mut module = xm::parse_xm(&data[pos..pos + xm_len])?;
    module.arranger = arranger;
    module.sanitize();
    Ok(module)
}

pub fn write_project(path: &Path, module: &Module) -> Result<()> {
    let bytes = encode_project(module)?;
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
    fn project_rejects_bad_magic_and_version() {
        assert!(parse_project(b"not a project").is_err());
        let mut m = Module::new(4);
        m.set_lane_ref(0, 1, LaneRef::Off);
        let mut bytes = encode_project(&m).unwrap();
        bytes[16] = 99; // corrupt version
        assert!(parse_project(&bytes).is_err());
    }
}
