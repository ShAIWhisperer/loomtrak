//! MIDI keyboard input (USB/ALSA/CoreMIDI/WinMM via midir).
//!
//! Incoming messages are parsed on midir's callback thread and delivered to
//! the UI thread through a channel; the UI thread applies them to previews and
//! pattern entry. Velocity, pitch bend, aftertouch and MIDI clock are ignored.

use std::sync::mpsc::Sender;

use midir::{Ignore, MidiInput, MidiInputConnection};

/// A MIDI message LoomTrak understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiEvent {
    NoteOn { note: u8, velocity: u8 },
    NoteOff { note: u8 },
    ControlChange { controller: u8, value: u8 },
}

/// Parse one raw MIDI message into a [`MidiEvent`]. Unknown messages and
/// malformed packets return `None`.
pub fn parse_midi_message(message: &[u8]) -> Option<MidiEvent> {
    let status = *message.first()? & 0xF0;
    match status {
        0x90 if message.len() >= 3 => {
            let note = message[1] & 0x7F;
            let velocity = message[2] & 0x7F;
            if velocity == 0 {
                Some(MidiEvent::NoteOff { note })
            } else {
                Some(MidiEvent::NoteOn { note, velocity })
            }
        }
        0x80 if message.len() >= 2 => Some(MidiEvent::NoteOff {
            note: message[1] & 0x7F,
        }),
        0xB0 if message.len() >= 3 => Some(MidiEvent::ControlChange {
            controller: message[1] & 0x7F,
            value: message[2] & 0x7F,
        }),
        _ => None,
    }
}

/// Live MIDI input connection(s). Dropping this handle closes the ports.
pub struct MidiInputHandle {
    pub ports: Vec<String>,
    _connections: Vec<MidiInputConnection<()>>,
}

/// Connect to every available MIDI input port and forward parsed events to
/// `tx`. Returns an empty handle when no MIDI input ports exist.
pub fn start_midi_input(tx: Sender<MidiEvent>) -> Result<MidiInputHandle, String> {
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
    for (port, name) in port_info {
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
                    let _ = tx.send(event);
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
    Ok(MidiInputHandle {
        ports: names,
        _connections: connections,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_note_on_off_and_control_change() {
        assert_eq!(
            parse_midi_message(&[0x90, 60, 100]),
            Some(MidiEvent::NoteOn {
                note: 60,
                velocity: 100
            })
        );
        // Note-on with velocity 0 is note-off.
        assert_eq!(
            parse_midi_message(&[0x93, 64, 0]),
            Some(MidiEvent::NoteOff { note: 64 })
        );
        assert_eq!(
            parse_midi_message(&[0x82, 48, 0]),
            Some(MidiEvent::NoteOff { note: 48 })
        );
        assert_eq!(
            parse_midi_message(&[0xB0, 64, 127]),
            Some(MidiEvent::ControlChange {
                controller: 64,
                value: 127
            })
        );
        assert_eq!(parse_midi_message(&[0xE0, 0, 64]), None);
        assert_eq!(parse_midi_message(&[0x90, 60]), None);
        assert_eq!(parse_midi_message(&[]), None);
    }
}
