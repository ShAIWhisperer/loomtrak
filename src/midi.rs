//! MIDI keyboard input (USB/ALSA/CoreMIDI/WinMM via midir).
//!
//! Incoming messages are parsed on midir's callback thread and delivered to
//! the UI thread through a channel; the UI thread applies them to previews,
//! pattern entry, transport and Launchkey controller mappings. Velocity,
//! pitch bend and aftertouch are ignored.

use std::sync::mpsc::Sender;

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

/// A MIDI message LoomTrak understands. `channel` is zero-based (0 = MIDI 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiEvent {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        note: u8,
    },
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
    ProgramChange {
        channel: u8,
        program: u8,
    },
    /// MIDI real-time transport/clock byte (0xFA Start, 0xFB Continue, 0xFC Stop).
    RealTime {
        status: u8,
    },
}

/// Which kind of input port an event arrived on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiPortKind {
    Generic,
    /// Novation Launchkey performing port (keys, drum pads, custom knobs).
    LaunchkeyMain,
    /// Novation Launchkey DAW port (transport buttons, Session pads, knobs).
    LaunchkeyDaw,
}

/// One parsed event together with its source port classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiInputEvent {
    pub event: MidiEvent,
    pub port: MidiPortKind,
}

/// Classify a MIDI port by its OS/ALSA/CoreMIDI name.
pub fn classify_port(name: &str) -> MidiPortKind {
    let lower = name.to_ascii_lowercase();
    if !lower.contains("launchkey") && !lower.contains("launch key") {
        return MidiPortKind::Generic;
    }
    if lower.contains("daw")
        || lower.contains("midi 2")
        || lower.contains("midi in 2")
        || lower.contains("midiin2")
        || lower.contains("midiout2")
        || lower.contains(" in 2")
        || lower.contains("#2")
        || lower.contains(",0,1]")
    {
        MidiPortKind::LaunchkeyDaw
    } else {
        MidiPortKind::LaunchkeyMain
    }
}

/// Parse one raw MIDI message into a [`MidiEvent`]. Unknown messages and
/// malformed packets return `None`.
pub fn parse_midi_message(message: &[u8]) -> Option<MidiEvent> {
    let raw_status = *message.first()?;
    if raw_status & 0x80 == 0 {
        return None;
    }
    let status = raw_status & 0xF0;
    let channel = raw_status & 0x0F;
    match status {
        0x90 if message.len() >= 3 => {
            let note = message[1] & 0x7F;
            let velocity = message[2] & 0x7F;
            if velocity == 0 {
                Some(MidiEvent::NoteOff { channel, note })
            } else {
                Some(MidiEvent::NoteOn {
                    channel,
                    note,
                    velocity,
                })
            }
        }
        0x80 if message.len() >= 2 => Some(MidiEvent::NoteOff {
            channel,
            note: message[1] & 0x7F,
        }),
        0xB0 if message.len() >= 3 => Some(MidiEvent::ControlChange {
            channel,
            controller: message[1] & 0x7F,
            value: message[2] & 0x7F,
        }),
        0xC0 if message.len() >= 2 => Some(MidiEvent::ProgramChange {
            channel,
            program: message[1] & 0x7F,
        }),
        0xF0 => match raw_status {
            0xFA | 0xFB | 0xFC => Some(MidiEvent::RealTime { status: raw_status }),
            _ => None,
        },
        _ => None,
    }
}

/// Live MIDI input connection(s). Dropping this handle closes the ports and
/// returns a configured Launchkey to standalone mode.
pub struct MidiInputHandle {
    pub ports: Vec<String>,
    pub launchkey_ports: Vec<String>,
    _connections: Vec<MidiInputConnection<()>>,
    launchkey_outputs: Vec<MidiOutputConnection>,
}

impl MidiInputHandle {
    pub fn has_launchkey_output(&self) -> bool {
        !self.launchkey_outputs.is_empty()
    }

    /// Send one raw MIDI message to every configured Launchkey DAW output.
    pub fn send_launchkey(&mut self, message: &[u8]) -> bool {
        let mut sent = false;
        for conn in &mut self.launchkey_outputs {
            if conn.send(message).is_ok() {
                sent = true;
            }
        }
        sent
    }
}

impl Drop for MidiInputHandle {
    fn drop(&mut self) {
        for conn in &mut self.launchkey_outputs {
            let _ = conn.send(&[0x9F, 0x0C, 0x00]);
        }
    }
}

/// Configure detected Launchkey DAW ports: enter DAW mode, put pads in Session
/// layout (notes are mapped to LoomTrak's mixer/pad controls) and select the
/// Pan pot mode (knob CCs 21..28).
fn configure_launchkey_outputs() -> Vec<MidiOutputConnection> {
    let mut configured = Vec::new();
    let Ok(probe) = MidiOutput::new("LoomTrak") else {
        return configured;
    };
    let ports: Vec<(_, String)> = probe
        .ports()
        .into_iter()
        .map(|port| {
            let name = probe
                .port_name(&port)
                .unwrap_or_else(|_| "MIDI output".to_string());
            (port, name)
        })
        .collect();
    drop(probe);
    for (port, name) in ports {
        if classify_port(&name) != MidiPortKind::LaunchkeyDaw {
            continue;
        }
        let Ok(output) = MidiOutput::new("LoomTrak") else {
            continue;
        };
        match output.connect(&port, "loomtrak-out") {
            Ok(mut conn) => {
                // Enter DAW mode, choose Session pad layout and Pan pot mode.
                let _ = conn.send(&[0x9F, 0x0C, 0x7F]);
                let _ = conn.send(&[0xBF, 0x03, 0x02]);
                let _ = conn.send(&[0xBF, 0x09, 0x03]);
                configured.push(conn);
            }
            Err(e) => eprintln!("loomtrak: could not open MIDI output '{name}': {e}"),
        }
    }
    configured
}

/// Connect to every available MIDI input port and forward parsed events to
/// `tx`. Returns an empty handle when no MIDI input ports exist.
pub fn start_midi_input(tx: Sender<MidiInputEvent>) -> Result<MidiInputHandle, String> {
    let mut probe =
        MidiInput::new("LoomTrak").map_err(|e| format!("cannot create MIDI input: {e}"))?;
    probe.ignore(Ignore::None);
    let port_info: Vec<(_, String)> = probe
        .ports()
        .into_iter()
        .map(|port| {
            let name = probe
                .port_name(&port)
                .unwrap_or_else(|_| "MIDI input".to_string());
            (port, name)
        })
        .collect();
    drop(probe);
    let mut connections = Vec::new();
    let mut names = Vec::new();
    let mut launchkey_ports = Vec::new();
    for (port, name) in port_info {
        let kind = classify_port(&name);
        if kind != MidiPortKind::Generic {
            launchkey_ports.push(name.clone());
        }
        // midir's `connect` consumes the MidiInput, so each port gets its own.
        let mut input =
            MidiInput::new("LoomTrak").map_err(|e| format!("cannot create MIDI input: {e}"))?;
        input.ignore(Ignore::None);
        let tx = tx.clone();
        match input.connect(
            &port,
            "loomtrak-read",
            move |_stamp, message, _| {
                if let Some(event) = parse_midi_message(message) {
                    let _ = tx.send(MidiInputEvent { event, port: kind });
                }
            },
            (),
        ) {
            Ok(connection) => {
                names.push(name);
                connections.push(connection);
            }
            Err(e) => eprintln!("loomtrak: could not open MIDI port '{name}': {e}"),
        }
    }
    let launchkey_outputs = if launchkey_ports.is_empty() {
        Vec::new()
    } else {
        configure_launchkey_outputs()
    };
    Ok(MidiInputHandle {
        ports: names,
        launchkey_ports,
        _connections: connections,
        launchkey_outputs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_note_on_off_control_change_and_channel() {
        assert_eq!(
            parse_midi_message(&[0x90, 60, 100]),
            Some(MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100
            })
        );
        // Note-on with velocity 0 is note-off.
        assert_eq!(
            parse_midi_message(&[0x93, 64, 0]),
            Some(MidiEvent::NoteOff {
                channel: 3,
                note: 64
            })
        );
        assert_eq!(
            parse_midi_message(&[0x82, 48, 0]),
            Some(MidiEvent::NoteOff {
                channel: 2,
                note: 48
            })
        );
        assert_eq!(
            parse_midi_message(&[0xB0, 64, 127]),
            Some(MidiEvent::ControlChange {
                channel: 0,
                controller: 64,
                value: 127
            })
        );
        assert_eq!(
            parse_midi_message(&[0xBF, 115, 127]),
            Some(MidiEvent::ControlChange {
                channel: 15,
                controller: 115,
                value: 127
            })
        );
        assert_eq!(
            parse_midi_message(&[0xC0, 5]),
            Some(MidiEvent::ProgramChange {
                channel: 0,
                program: 5
            })
        );
        assert_eq!(
            parse_midi_message(&[0xFA]),
            Some(MidiEvent::RealTime { status: 0xFA })
        );
        assert_eq!(
            parse_midi_message(&[0xFC]),
            Some(MidiEvent::RealTime { status: 0xFC })
        );
        assert_eq!(parse_midi_message(&[0xE0, 0, 64]), None);
        assert_eq!(parse_midi_message(&[0xF8]), None);
        assert_eq!(parse_midi_message(&[0x90, 60]), None);
        assert_eq!(parse_midi_message(&[]), None);
    }

    #[test]
    fn classifies_launchkey_ports() {
        assert_eq!(
            classify_port("Launchkey Mini MK3 MIDI 1"),
            MidiPortKind::LaunchkeyMain
        );
        assert_eq!(
            classify_port("Launchkey Mini MK3 MIDI 2"),
            MidiPortKind::LaunchkeyDaw
        );
        assert_eq!(
            classify_port("Launchkey Mini MK3 DAW Port"),
            MidiPortKind::LaunchkeyDaw
        );
        assert_eq!(
            classify_port("MIDIIN2 (Launchkey Mini MK3)"),
            MidiPortKind::LaunchkeyDaw
        );
        assert_eq!(
            classify_port("Launchkey Mini 25 MK4 MIDI 1"),
            MidiPortKind::LaunchkeyMain
        );
        assert_eq!(
            classify_port("Launchkey Mini 25 MK4 DAW"),
            MidiPortKind::LaunchkeyDaw
        );
        assert_eq!(
            classify_port("Launchkey Mini MK3 Launchkey Mi #2"),
            MidiPortKind::LaunchkeyDaw
        );
        assert_eq!(
            classify_port("Midi Through:Midi Through Port-0"),
            MidiPortKind::Generic
        );
        assert_eq!(classify_port("Keystation Mini 32"), MidiPortKind::Generic);
    }
}
