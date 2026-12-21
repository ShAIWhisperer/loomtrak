use std::path::{Path, PathBuf};
use std::process::ExitCode;

use loomtrak::demo::build_demo_song;
use loomtrak::engine::render_module;
use loomtrak::model::{describe_module, Module};
use loomtrak::wav::{write_wav, write_wav_mono};
use loomtrak::{load_module, load_module_with_notes, save_module};

const HELP: &str = "\
LoomTrak — a dual-engine retro tracker in Rust (XM + ProTracker MOD)
Opens XM, MOD, S3M (Scream Tracker 3), IT (Impulse Tracker) and .loomtrak files;
S3M/IT are converted to the XM engine on load and save as XM.

USAGE:
    loomtrak [OPTIONS] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.loomtrak]
                                               Open the tracker GUI (optionally loading a module/project)
    loomtrak render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]
                                          Render a module to a 16-bit stereo WAV
    loomtrak info <FILE>                       Print module / instrument information
                                               (plus S3M/IT import notes)
    loomtrak export-mod <FILE> [-o OUT.mod]    Export a module as 4-channel ProTracker MOD
    loomtrak demo [OUT.xm]                     Write the built-in demo song as XM
    loomtrak acid-demo [OUT] [--bare]          Write the ACID-1 synth demo groove (.loomtrak keeps
                                               the synth live; .xm bounces it to a sample);
                                               --bare = the acid line alone
    loomtrak samplepack [DIR]                  Export Starter Kit WAV samples + starter.xm
    loomtrak help | --help                     Show this help
    loomtrak version | --version               Show version

GUI OPTIONS:
    --screenshot FILE.ppm                 Render the initial screen to a binary PPM and exit
    --screen pattern|instrument|sample|orders|arranger|jam|help|tutorial|vis|beat|acid
                                          Initial editor screen (for --screenshot)
    --crt off|clean|arcade                CRT monitor look for this session (and --screenshot,
                                          which then writes a 1920x1080 image)
    --skin NAME                           Colour skin for this session (and --screenshot):
                                          default|amber|phosphor|funky|disco|hiphop|rock|
                                          modern|futuristic|vaporwave
    --dialog open|save|project|export|import|message|confirm|prompt|fxassist|tools|soundlab|soundlab-chip|lanepicker|info|masterfx|help
                                          Open a dialog/help overlay immediately (handy with --screenshot)
    --mute-audio                          Do not open an audio device (useful for testing)
    --no-midi                             Do not connect MIDI input ports
    --scale 1|2                           Initial window scale (default 2; default 1 on ARM64 Linux; freely resizable)

GUI CONTROLS (press F1 for contextual visual help on the current screen/dialog;
the MANUAL tab has the full reference; every dialog also has a ? help button):
    F2 Pattern  F3 Inst  F4 Sample  F12 Orders  MATRIX  Ctrl+J Jam  MANUAL  Ctrl+K VIS
    Ctrl+G cycle CRT display look (OFF / CLEAN / ARCADE; fine-tune on the VIS tab)
    Ctrl+Shift+B BEAT drum machine: 16-step grid, synthesized kits, swing, presets, randomize
    Ctrl+Shift+G cycle colour skins (Retro Amber, Green Phosphor, Funky 70s, Disco,
             Hip Hop, Rock, Modern, Futuristic, Vaporwave; SKIN picker on the VIS tab)
    Ctrl+Shift+A Acid Lab: ACID-1 live bass synth with a 16-step accent/slide sequencer
             (piano keys=note, A accent, L slide, Del rest, F randomize, Tab/-/= knobs)
    Ctrl+B Master FX rack: filter, bitcrusher, delay, reverb on the output and WAV exports
             (presets LO-FI / DUB DELAY / BIG HALL / TELEPHONE / 8-BIT; FX button on MSTR row)
    F5 Play song   F6 Play pattern   F7 Play from cursor   F8 Stop   P Pause/Resume
    F9 Open module   F10 Save XM   F11 Export WAV   Ctrl+M Export MOD
    Ctrl+Shift+W export current pattern WAV   Ctrl+Shift+R rescan MIDI inputs (top bar PAT WAV / RESCAN)
    Ctrl+F toggles playback follow
    Window: resizable 16:9; persistent sidebar has instruments, mixer (M/S/MSTR) and inspector.
    Pattern: channel bar below rows scrolls channels (drag/click/arrows, Shift+Tab prev).
    WAV export runs in the background with a progress dialog and Cancel (Esc).
    Pattern: Enter opens FX Assist (named effects, sliders, presets), Space=edit mode,
             Shift+Arrows or mouse drag=select block (drag edges auto-scroll; click CH header=track),
             Ctrl+C/X/V=copy/cut/paste, Ctrl+A=select all, Ctrl+E=interpolate,
             Ctrl+Shift+Up/Down=transpose, piano keys enter notes, arrows move the cursor.
    F3:      SAMPLE MAP click=cycle, drag=paint, MAP ALL; New Ins/Dup Ins/Dup Smp/To New Ins.
    Global:  I Song Info (name, author/tracker, format, counts, duration).
             Ctrl+T opens the 10-lesson Guided Tutorial (LoomTrak Academy).
    Matrix:  Ctrl+Shift+M opens the Song Arranger. Enter/click picks a lane's source
             pattern, Del=primary, O=OFF, U/To Pat=materialize new pattern,
             Ins=+slot, Ctrl+Del=-slot. Ctrl+Shift+S saves a .loomtrak project;
             saving XM/MOD flattens arranger lanes into standard patterns.
";

fn main() -> ExitCode {
    // Behave like a regular Unix filter when stdout is piped into e.g. `head`.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("loomtrak: {e}");
            ExitCode::from(1)
        }
    }
}

fn run(args: Vec<String>) -> loomtrak::error::Result<ExitCode> {
    let Some(first) = args.first() else {
        return run_gui(Vec::new());
    };
    match first.as_str() {
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        "version" | "--version" | "-V" => {
            println!(
                "loomtrak {} (dual-engine retro tracker)",
                env!("CARGO_PKG_VERSION")
            );
            Ok(ExitCode::SUCCESS)
        }
        "render" => cmd_render(&args[1..]),
        "info" => cmd_info(&args[1..]),
        "export-mod" => cmd_export_mod(&args[1..]),
        "demo" => cmd_demo(&args[1..]),
        "acid-demo" => cmd_acid_demo(&args[1..]),
        "samplepack" => cmd_samplepack(&args[1..]),
        _ => run_gui(args),
    }
}

fn run_gui(args: Vec<String>) -> loomtrak::error::Result<ExitCode> {
    match loomtrak::ui::run_gui(args) {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(e) => Err(loomtrak::error::Ft2Error::Format(e)),
    }
}

fn cmd_demo(args: &[String]) -> loomtrak::error::Result<ExitCode> {
    let out = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("demo.xm"));
    let mut m = build_demo_song();
    save_module(&out, &m)?;
    m.modified = false;
    println!(
        "Wrote demo song '{}' to {} ({})",
        m.name,
        out.display(),
        describe_module(&m)
    );
    Ok(ExitCode::SUCCESS)
}

fn cmd_acid_demo(args: &[String]) -> loomtrak::error::Result<ExitCode> {
    let mut out: Option<PathBuf> = None;
    let mut bare = false;
    for a in args {
        match a.as_str() {
            "--bare" => bare = true,
            "-h" | "--help" => {
                println!("usage: loomtrak acid-demo [OUT.loomtrak|OUT.xm] [--bare]");
                return Ok(ExitCode::SUCCESS);
            }
            other if other.starts_with('-') => {
                eprintln!("loomtrak acid-demo: unknown option {other}");
                return Ok(ExitCode::from(2));
            }
            path => out = Some(PathBuf::from(path)),
        }
    }
    let out = out.unwrap_or_else(|| PathBuf::from("acid_demo.loomtrak"));
    let m = loomtrak::livesynth::demo::build_acid_demo(bare);
    let project = out
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("loomtrak"));
    let note = if project {
        loomtrak::project::write_project(&out, &m)?;
        "ACID-1 stays a live synth".to_string()
    } else {
        let bounced = loomtrak::save_module_with_report(&out, &m)?;
        loomtrak::livesynth::bounce_summary(&bounced).unwrap_or_default()
    };
    println!(
        "Wrote '{}' to {} ({}; {note})",
        m.name,
        out.display(),
        describe_module(&m)
    );
    Ok(ExitCode::SUCCESS)
}

fn sample_slug(name: &str) -> String {
    let mut out = String::new();
    let mut last_sep = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_sep = false;
        } else if !last_sep && !out.is_empty() {
            out.push('_');
            last_sep = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "sample".into()
    } else {
        out
    }
}

fn cmd_samplepack(args: &[String]) -> loomtrak::error::Result<ExitCode> {
    if args.len() > 1 {
        eprintln!("usage: loomtrak samplepack [DIR]");
        return Ok(ExitCode::from(2));
    }
    let dir = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("starter-kit"));
    if dir.exists() && !dir.is_dir() {
        return Err(loomtrak::error::Ft2Error::Format(format!(
            "{} exists and is not a directory",
            dir.display()
        )));
    }
    std::fs::create_dir_all(&dir)?;
    let kit = loomtrak::starter::build_starter_instruments();
    let mut total_frames = 0usize;
    for (i, ins) in kit.iter().enumerate() {
        if let Some(sample) = ins.samples.first() {
            let file_name = format!("{:02}_{}.wav", i + 1, sample_slug(&ins.name));
            let path = dir.join(file_name);
            write_wav_mono(&path, 8363, &sample.data)?;
            total_frames += sample.data.len();
            println!(
                "Wrote {} ({} frames{})",
                path.display(),
                sample.data.len(),
                if sample.has_valid_loop() {
                    format!(", loop {}f", sample.loop_length)
                } else {
                    String::new()
                }
            );
        }
    }
    let mut module = loomtrak::starter::build_starter_module();
    module.modified = false;
    let xm_path = dir.join("starter.xm");
    save_module(&xm_path, &module)?;
    println!(
        "Wrote {} ({} instruments, {} sample frames total, {})",
        xm_path.display(),
        kit.len(),
        total_frames,
        describe_module(&module)
    );
    Ok(ExitCode::SUCCESS)
}

fn cmd_info(args: &[String]) -> loomtrak::error::Result<ExitCode> {
    let Some(path) = args.first() else {
        eprintln!("usage: loomtrak info <FILE>");
        return Ok(ExitCode::from(2));
    };
    let (m, notes) = load_module_with_notes(Path::new(path))?;
    print_info(&m);
    if !notes.is_empty() {
        println!("Import notes (S3M/IT conversion):");
        for n in &notes {
            println!("  - {n}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn print_info(m: &Module) {
    println!(
        "Name:       {}",
        if m.name.is_empty() {
            "(untitled)"
        } else {
            &m.name
        }
    );
    println!("Tracker:    {}", m.tracker);
    println!("Channels:   {}", m.channels);
    println!("Orders:     {} (restart {})", m.orders.len(), m.restart_pos);
    println!("Patterns:   {}", m.patterns.len());
    let mut pat_desc = Vec::new();
    for (i, p) in m.patterns.iter().enumerate() {
        let used = p.cells.iter().filter(|c| !c.is_empty()).count();
        pat_desc.push(format!("{:02}:{}r/{}ev", i, p.rows, used));
        if pat_desc.len() >= 8 {
            pat_desc.push("...".into());
            break;
        }
    }
    println!("Patterns:   {}", pat_desc.join(" "));
    println!("Speed/BPM:  {} ticks/row, {} BPM", m.speed, m.bpm);
    if m.has_arranger_overrides() {
        println!(
            "Arranger:   {} lane override(s) (non-destructive; XM/MOD export flattens)",
            m.arranger_override_count()
        );
    }
    println!(
        "Frequency:  {}",
        if m.linear() {
            "XM linear periods"
        } else {
            "ProTracker Amiga periods"
        }
    );
    println!(
        "Duration:   ~{:.1}s (initial tempo, ignoring jumps)",
        m.rough_duration_secs()
    );
    println!("Order list: {:?}", &m.orders[..m.orders.len().min(16)]);
    let mut count = 0;
    for (i, ins) in m.instruments.iter().enumerate() {
        if ins.is_empty() && ins.name.is_empty() {
            continue;
        }
        count += 1;
        let mut desc = format!(
            "  {:02} {:<22} samples={}",
            i + 1,
            ins.name,
            ins.samples.len()
        );
        for (j, s) in ins.samples.iter().enumerate() {
            desc.push_str(&format!(
                " [{} {} fr, {}bit, vol {}, fin {}, pan {}, loop {} {}+{}]",
                j + 1,
                s.data.len(),
                s.bits,
                s.volume,
                s.finetune,
                s.panning,
                s.loop_type.label(),
                s.loop_start,
                s.loop_length
            ));
        }
        if ins.vol_env.enabled() {
            desc.push_str(&format!(
                " vol_env={}pts/f{:X}",
                ins.vol_env.points.len(),
                ins.vol_env.flags
            ));
        }
        if ins.pan_env.enabled() {
            desc.push_str(&format!(
                " pan_env={}pts/f{:X}",
                ins.pan_env.points.len(),
                ins.pan_env.flags
            ));
        }
        println!("{desc}");
        if count >= 16 && i + 1 < m.instruments.len() {
            println!("  ...");
            break;
        }
    }
    if count == 0 {
        println!("Instruments: none");
    }
}

fn cmd_export_mod(args: &[String]) -> loomtrak::error::Result<ExitCode> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("loomtrak export-mod: missing value for -o");
                    return Ok(ExitCode::from(2));
                }
                output = Some(PathBuf::from(&args[i]));
            }
            "-h" | "--help" => {
                println!("usage: loomtrak export-mod <FILE> [-o OUT.mod]");
                return Ok(ExitCode::SUCCESS);
            }
            other if other.starts_with('-') => {
                eprintln!("loomtrak export-mod: unknown option {other}");
                return Ok(ExitCode::from(2));
            }
            other => {
                if input.is_some() {
                    eprintln!("loomtrak export-mod: multiple input files given");
                    return Ok(ExitCode::from(2));
                }
                input = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }
    let Some(input) = input else {
        eprintln!("usage: loomtrak export-mod <FILE> [-o OUT.mod]");
        return Ok(ExitCode::from(2));
    };
    let output = output.unwrap_or_else(|| {
        let mut p = input.clone();
        p.set_extension("mod");
        p
    });
    let m = load_module(&input)?;
    let report = loomtrak::modfile::save_mod(&output, &m)?;
    println!(
        "Wrote {} ({} channels, {} patterns, {} sample slots, {} orders)",
        output.display(),
        report.channels_used,
        report.patterns_written,
        report.sample_slots,
        report.orders_written
    );
    for w in &report.warnings {
        eprintln!("note: {w}");
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_render(args: &[String]) -> loomtrak::error::Result<ExitCode> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut rate: u32 = 44100;
    let mut duration: f64 = 600.0;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("loomtrak render: missing value for -o");
                    return Ok(ExitCode::from(2));
                }
                output = Some(PathBuf::from(&args[i]));
            }
            "--rate" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("loomtrak render: missing value for --rate");
                    return Ok(ExitCode::from(2));
                }
                rate = args[i].parse().unwrap_or(0);
                if !(8000..=192000).contains(&rate) {
                    eprintln!("loomtrak render: --rate must be between 8000 and 192000");
                    return Ok(ExitCode::from(2));
                }
            }
            "--duration" | "--seconds" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("loomtrak render: missing value for --duration");
                    return Ok(ExitCode::from(2));
                }
                duration = args[i].parse().unwrap_or(-1.0);
                if !(0.1..=7200.0).contains(&duration) {
                    eprintln!("loomtrak render: --duration must be between 0.1 and 7200 seconds");
                    return Ok(ExitCode::from(2));
                }
            }
            "-h" | "--help" => {
                println!(
                    "usage: loomtrak render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]"
                );
                return Ok(ExitCode::SUCCESS);
            }
            other if other.starts_with('-') => {
                eprintln!("loomtrak render: unknown option {other}");
                return Ok(ExitCode::from(2));
            }
            other => {
                if input.is_some() {
                    eprintln!("loomtrak render: multiple input files given");
                    return Ok(ExitCode::from(2));
                }
                input = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }
    let Some(input) = input else {
        eprintln!("usage: loomtrak render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]");
        return Ok(ExitCode::from(2));
    };
    let output = output.unwrap_or_else(|| {
        let mut p = input.clone();
        p.set_extension("wav");
        p
    });
    let m = load_module(&input)?;
    eprintln!(
        "Rendering '{}' ({} channels, {} patterns, {} orders) at {} Hz...",
        m.name,
        m.channels,
        m.patterns.len(),
        m.orders.len(),
        rate
    );
    let audio = render_module(&m, rate, duration);
    write_wav(&output, rate, &audio)?;
    let frames = audio.len() / 2;
    let peak = audio.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    let rms = (audio.iter().map(|x| x * x).sum::<f32>() / audio.len().max(1) as f32).sqrt();
    println!(
        "Wrote {} ({:.2}s, {} frames, peak {:.2}, rms {:.3})",
        output.display(),
        frames as f64 / rate as f64,
        frames,
        peak,
        rms
    );
    Ok(ExitCode::SUCCESS)
}
