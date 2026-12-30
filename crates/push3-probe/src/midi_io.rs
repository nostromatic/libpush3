//! Shared MIDI port selection, LED clearing, and hex formatting helpers for `push3-probe`.

use midir::{Ignore, MidiInput, MidiInputPort, MidiOutput, MidiOutputConnection};
use push3_core::constants::{PAD_NOTE_MAX, PAD_NOTE_MIN};
use push3_core::sysex::{MidiMode, set_midi_mode};

/// Formats bytes as uppercase space-separated hex (e.g. `F0 00 21 1D`).
pub fn format_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Selects the Push 3 Live MIDI port index from a list of OS MIDI port names.
pub fn pick_push3_live_port_index(
    names: &[String],
    override_substr: Option<&str>,
) -> Result<usize, String> {
    if let Some(sub) = override_substr {
        let needle = sub.to_ascii_lowercase();
        return names
            .iter()
            .position(|n| n.to_ascii_lowercase().contains(&needle))
            .ok_or_else(|| format!("No MIDI port matching '{sub}'"));
    }

    // Prefer Push 3 Live Port (exclude Windows MIDIIN2/MIDIOUT2/3, User, External ports).
    if let Some(idx) = names.iter().position(|n| {
        let lower = n.to_ascii_lowercase();
        lower.contains("push 3")
            && !lower.contains("user")
            && !lower.contains("external")
            && !lower.contains("midiin2")
            && !lower.contains("midiout2")
            && !lower.contains("midiin3")
            && !lower.contains("midiout3")
    }) {
        return Ok(idx);
    }

    names
        .iter()
        .position(|n| n.to_ascii_lowercase().contains("push"))
        .ok_or_else(|| {
            "No Ableton Push 3 MIDI port found. Run `push3-probe info` to inspect ports."
                .to_string()
        })
}

/// Opens a `midir` MIDI input client and locates the Push 3 Live input port.
pub fn find_live_midi_in(
    client_name: &str,
    override_substr: Option<&str>,
) -> Result<(MidiInput, MidiInputPort, String), Box<dyn std::error::Error>> {
    let mut midi_in = MidiInput::new(client_name)?;
    midi_in.ignore(Ignore::None);
    let ports = midi_in.ports();
    let names: Vec<String> = ports
        .iter()
        .map(|p| midi_in.port_name(p))
        .collect::<Result<_, _>>()?;
    let idx = pick_push3_live_port_index(&names, override_substr)?;
    let port = ports
        .into_iter()
        .nth(idx)
        .ok_or("MIDI input port vanished")?;
    Ok((midi_in, port, names[idx].clone()))
}

/// Opens a `midir` MIDI output connection to the Push 3 Live port and switches it into Live Mode.
pub fn open_live_midi_out(
    client_name: &str,
    override_substr: Option<&str>,
) -> Result<(MidiOutputConnection, String), Box<dyn std::error::Error>> {
    let midi_out = MidiOutput::new(client_name)?;
    let ports = midi_out.ports();
    let names: Vec<String> = ports
        .iter()
        .map(|p| midi_out.port_name(p))
        .collect::<Result<_, _>>()?;
    let idx = pick_push3_live_port_index(&names, override_substr)?;
    let port = ports
        .into_iter()
        .nth(idx)
        .ok_or("MIDI output port vanished")?;
    let mut conn = midi_out.connect(&port, client_name)?;
    conn.send(&set_midi_mode(MidiMode::Live))?;
    Ok((conn, names[idx].clone()))
}

/// Turns off all 128 button LEDs and all 64 pad LEDs on the connected Push 3.
pub fn clear_all_leds(conn: &mut MidiOutputConnection) {
    for cc in 0..=127u8 {
        let _ = conn.send(&[0xB0, cc, 0]);
    }
    for note in PAD_NOTE_MIN..=PAD_NOTE_MAX {
        let _ = conn.send(&[0x90, note, 0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_windows_push3_live_port_over_user_and_external() {
        let win_ports = vec![
            "Microsoft GS Wavetable Synth".to_string(),
            "MIDIOUT2 (Ableton Push 3 MIDI)".to_string(),
            "MIDIOUT3 (Ableton Push 3 MIDI)".to_string(),
            "Ableton Push 3 MIDI".to_string(),
        ];
        assert_eq!(pick_push3_live_port_index(&win_ports, None), Ok(3));
        assert_eq!(
            pick_push3_live_port_index(&win_ports, Some("MIDIOUT2")),
            Ok(1)
        );
        assert!(pick_push3_live_port_index(&win_ports, Some("NonExistent")).is_err());
    }

    #[test]
    fn picks_macos_push3_live_port_over_user_and_external() {
        let mac_ports = vec![
            "Ableton Push 3 User Port".to_string(),
            "Ableton Push 3 External Port".to_string(),
            "Ableton Push 3 Live Port".to_string(),
        ];
        assert_eq!(pick_push3_live_port_index(&mac_ports, None), Ok(2));
    }

    #[test]
    fn format_hex_renders_uppercase_bytes() {
        assert_eq!(format_hex(&[]), "");
        assert_eq!(format_hex(&[0xF0, 0x00, 0x21, 0x1D]), "F0 00 21 1D");
    }
}
