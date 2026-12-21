//! Screen rendering for the tracker UI, written into a 960x540 logical framebuffer.

use crate::chipsynth;
use crate::engine::master_fx::{FxModule, FxParam, FxPreset, MasterFxSettings};
use crate::engine::{Engine, PlayMode, MAX_CHANNEL_VOLUME, MAX_MASTER_VOLUME, SCOPE_LEN};
use crate::model::*;
use crate::synth;

use super::acid_lab::{self, ACID_TEXT};
use super::app::*;
use super::beat;
use super::context_help;
use super::fb::*;
use super::fx_assist;
use super::input::FILE_VISIBLE_ROWS;
use super::layout::*;
use super::pattern_tools;
use super::tutorial;
use super::visualizer;

pub fn render(app: &App, eng: &Engine) -> (Frame, Vec<Hotspot>) {
    let mut f = Frame::new();
    let mut spots: Vec<Hotspot> = Vec::new();
    draw_top_bar(&mut f, app, eng, &mut spots);
    draw_deck(&mut f, app, eng, &mut spots);
    draw_tabs(&mut f, app, eng, &mut spots);
    match app.screen {
        Screen::Pattern => draw_pattern(&mut f, app, eng, &mut spots),
        Screen::Instrument => {
            draw_instrument(&mut f, app, eng, &mut spots);
            draw_instrument_bottom(&mut f, app, eng, &mut spots);
        }
        Screen::Sample => {
            draw_sample(&mut f, app, eng, &mut spots);
            draw_sample_stats(&mut f, app, eng);
        }
        Screen::Orders => draw_orders(&mut f, app, eng, &mut spots),
        Screen::Arranger => draw_arranger(&mut f, app, eng, &mut spots),
        Screen::Jam => draw_jam(&mut f, app, eng, &mut spots),
        Screen::Help => draw_help(&mut f),
        Screen::Tutorial => draw_tutorial(&mut f, app, &mut spots),
        Screen::Visualizer => visualizer::draw(&mut f, app, eng, &mut spots),
        Screen::Beat => beat::draw(&mut f, app, eng, &mut spots),
        Screen::Acid => acid_lab::draw(&mut f, app, eng, &mut spots),
    }
    draw_sidebar(&mut f, app, eng, &mut spots);
    draw_status(&mut f, app, eng);
    if let Some(dialog) = &app.dialog {
        spots.clear();
        draw_modal(&mut f, app, eng, dialog, &mut spots);
    }
    if let Some(help) = &app.context_help {
        spots.clear();
        context_help::draw(&mut f, app, help, &mut spots);
    }
    (f, spots)
}

fn hex(v: u32, digits: usize) -> String {
    format!("{:0width$X}", v, width = digits)
}

/// Warm golden light used to illuminate notes and their instrument/effect
/// columns as a row passes through the playhead band. It is brighter/warmer
/// than the normal instrument yellow, so those digits visibly light up too.
const PLAY_GLOW_COLOR: u32 = 0xFFF0B8;
/// Strength of the row-number highlight in the first column during active
/// playback (65% of the full highlight, i.e. 35% softer than before).
const PLAY_ROW_NUMBER_GLOW: f32 = 0.65;

/// Dim slate-grey colours for rows belonging to the previous/next pattern
/// shown above/below the current pattern in the centered follow view.
fn adjacent_color(ch: char, color: u32) -> u32 {
    if color == DGRAY {
        if ch == ' ' {
            BLACK
        } else {
            0x253446
        }
    } else {
        mix_rgb(mix_rgb(color, BLACK, 0.55), 0x3A4E64, 0.28)
    }
}

/// Linear RGB interpolation for the soft playhead illumination.
fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xff) as f32;
        let cb = ((b >> shift) & 0xff) as f32;
        (ca + (cb - ca) * t).round() as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Subtle cool tint applied to even-numbered channel lanes (CH02, CH04, ...).
/// Odd-numbered lanes (CH01, CH03, ...) keep the darker row base so adjacent
/// columns are easier to tell apart at a glance.
const LANE_EVEN_TINT: u32 = 0x6A8CAE;
const LANE_EVEN_AMOUNT: f32 = 0.14;

/// Full-row background bands marking beat rows (every 4 rows) and stronger
/// bar rows (every 16), matching the row-number emphasis so lines are easy to
/// trace across all channels. The cursor row stays distinct above them.
const CURSOR_ROW_BG: u32 = 0x001A40;
const BEAT_ROW_BG: u32 = 0x0D1A24;
const BAR_ROW_BG: u32 = 0x152A38;
const ADJ_BEAT_ROW_BG: u32 = 0x08121A;
const ADJ_BAR_ROW_BG: u32 = 0x0E1D28;

fn pattern_row_bg(adjacent: bool, row: usize, is_cursor_row: bool) -> u32 {
    if is_cursor_row {
        CURSOR_ROW_BG
    } else if adjacent {
        if row % 16 == 0 {
            ADJ_BAR_ROW_BG
        } else if row % 4 == 0 {
            ADJ_BEAT_ROW_BG
        } else {
            BLACK
        }
    } else if row % 16 == 0 {
        BAR_ROW_BG
    } else if row % 4 == 0 {
        BEAT_ROW_BG
    } else {
        BLACK
    }
}

fn pattern_lane_bg(base: u32, ch: usize) -> u32 {
    if ch % 2 == 0 {
        base
    } else {
        mix_rgb(base, LANE_EVEN_TINT, LANE_EVEN_AMOUNT)
    }
}

fn fill_pattern_lane_stripes(
    f: &mut Frame,
    scroll_channel: usize,
    total_channels: usize,
    y: i32,
    h: i32,
    base: u32,
) {
    if h <= 0 {
        return;
    }
    let visible = total_channels
        .saturating_sub(scroll_channel)
        .min(PAT_VISIBLE_CHANNELS);
    for slot in 0..visible {
        let ch = scroll_channel + slot;
        let col = pattern_lane_bg(base, ch);
        if col != base {
            let x0 = PAT_GUTTER + slot as i32 * PAT_CELL_W;
            f.fill(x0, y, PAT_CELL_W - 2, h, col);
        }
    }
}

fn spot(spots: &mut Vec<Hotspot>, x: i32, y: i32, w: i32, h: i32, action: Action) {
    spots.push(Hotspot { x, y, w, h, action });
}

fn draw_parts_owned(f: &mut Frame, x: i32, y: i32, parts: &[(String, u32)]) -> i32 {
    let mut cx = x;
    for (s, c) in parts {
        cx = f.text(cx, y, s, *c);
    }
    cx
}

// ---------------------------------------------------------------------------
// Top bar, deck, tabs, status
// ---------------------------------------------------------------------------

fn draw_top_bar(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    f.fill(0, 0, SCREEN_W as i32, TOP_H, PANEL_HEAD);
    f.hline(0, TOP_H - 1, SCREEN_W as i32, BLACK);
    f.text(6, 4, "Loom", LCYAN);
    f.text(6 + 4 * 8, 4, "Trak", YELLOW);
    // Engine badge (XM linear vs ProTracker/Amiga periods). Click to toggle.
    let badge = if eng.module.linear() {
        "XM-LIN"
    } else {
        "PT-AMI"
    };
    let badge_bg = if eng.module.linear() {
        0x000066
    } else {
        0x223300
    };
    f.fill(78, 2, 56, 12, badge_bg);
    f.rect(
        78,
        2,
        56,
        12,
        if eng.module.linear() { LCYAN } else { LGREEN },
    );
    f.text(
        86,
        4,
        badge,
        if eng.module.linear() { LCYAN } else { LGREEN },
    );
    spots.push(Hotspot {
        x: 78,
        y: 2,
        w: 56,
        h: 12,
        action: Action::ToggleLinear,
    });

    let module = &eng.module;
    let mut name = if !module.name.is_empty() {
        module.name.clone()
    } else if let Some(p) = &module.path {
        p.file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "untitled".into())
    } else {
        "untitled".to_string()
    };
    name = take_chars(&name, 28);
    f.text(144, 4, &name, LCYAN);
    if module.modified {
        f.text(144 + name.chars().count() as i32 * 8, 4, "*", YELLOW);
    }
    spot(spots, 144, 0, 238, TOP_H, Action::SongInfo);

    let song_active = eng.playing && eng.mode == PlayMode::Song && !eng.paused;
    let pat_active = eng.playing && eng.mode == PlayMode::Pattern && !eng.paused;
    f.button(392, 2, 60, 12, "PLAY", LGRAY, 0x000066, song_active);
    spot(spots, 392, 2, 60, 12, Action::PlaySong);
    f.button(456, 2, 48, 12, "PTN", LGRAY, 0x000066, pat_active);
    spot(spots, 456, 2, 48, 12, Action::PlayPattern);
    f.button(508, 2, 58, 12, "STOP", LGRAY, 0x000066, false);
    spot(spots, 508, 2, 58, 12, Action::Stop);
    let paused = eng.playing && eng.paused;
    f.button(
        570,
        2,
        56,
        12,
        if paused { "RESUME" } else { "PAUSE" },
        LGRAY,
        0x000066,
        paused,
    );
    spot(spots, 570, 2, 56, 12, Action::PauseResume);
    // Record arm (live note recording while playing).
    let rec_on = app.live_record;
    f.fill(632, 2, 44, 12, if rec_on { 0x660000 } else { 0x000044 });
    f.rect(632, 2, 44, 12, if rec_on { LRED } else { PANEL_LINE_DIM });
    f.text(642, 4, "REC", if rec_on { LRED } else { LGRAY });
    spot(spots, 632, 2, 44, 12, Action::ToggleRecord);
    let (state, col) = if eng.playing {
        if eng.paused {
            ("PAUSED", YELLOW)
        } else {
            match eng.mode {
                PlayMode::Song => ("SONG", YELLOW),
                PlayMode::Pattern => ("PTN", YELLOW),
                PlayMode::Jam => ("JAM", LCYAN),
            }
        }
    } else {
        ("STOPPED", LGRAY)
    };
    f.text(682, 4, state, col);
    f.button(740, 2, 54, 12, "RESCAN", LGRAY, 0x000044, false);
    spot(spots, 740, 2, 54, 12, Action::RescanMidi);
    f.button(798, 2, 60, 12, "PAT WAV", LGRAY, 0x000044, false);
    spot(spots, 798, 2, 60, 12, Action::ExportPatternWav);
    f.button(862, 2, 90, 12, "? HELP  F1", LGRAY, 0x000044, false);
    spot(spots, 862, 2, 90, 12, Action::OpenContextHelp);
}

fn draw_deck(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    let ins_num = app.current_instrument_number();
    let ins = &module.instruments[(ins_num - 1) as usize];

    // ---- Panel A: instrument -------------------------------------------
    f.panel(0, DECK_Y, 224, DECK_H, "INSTRUMENT", YELLOW);
    let y = DECK_Y + 12;
    f.text(6, y, "INS", DGRAY);
    f.button(30, y - 2, 14, 12, "<", WHITE, 0x000066, false);
    spot(spots, 30, y - 2, 14, 12, Action::InstrPrev);
    f.fill(46, y - 2, 24, 12, BLACK);
    f.rect(46, y - 2, 24, 12, PANEL_LINE_DIM);
    f.text(50, y, &hex(ins_num as u32, 2), YELLOW);
    f.button(72, y - 2, 14, 12, ">", WHITE, 0x000066, false);
    spot(spots, 72, y - 2, 14, 12, Action::InstrNext);
    let iname = if ins.name.is_empty() {
        "(unnamed)"
    } else {
        &ins.name
    };
    f.text_lim(
        92,
        y,
        iname,
        if ins.name.is_empty() { DGRAY } else { WHITE },
        16,
    );

    let y2 = y + 12;
    f.text(6, y2, "SMP", DGRAY);
    let nsmp = ins.samples.len();
    f.button(
        30,
        y2 - 2,
        14,
        12,
        "<",
        if nsmp > 0 { WHITE } else { DGRAY },
        0x000066,
        false,
    );
    spot(spots, 30, y2 - 2, 14, 12, Action::SamplePrev);
    f.fill(46, y2 - 2, 24, 12, BLACK);
    f.rect(46, y2 - 2, 24, 12, PANEL_LINE_DIM);
    f.text(
        48,
        y2,
        &format!(
            "{}/{}",
            if nsmp == 0 {
                0
            } else {
                app.selected_sample + 1
            },
            nsmp
        ),
        if nsmp > 0 { YELLOW } else { DGRAY },
    );
    f.button(
        72,
        y2 - 2,
        14,
        12,
        ">",
        if nsmp > 0 { WHITE } else { DGRAY },
        0x000066,
        false,
    );
    spot(spots, 72, y2 - 2, 14, 12, Action::SampleNext);
    let sname = ins
        .samples
        .get(app.selected_sample)
        .map(|s| s.name.as_str())
        .unwrap_or("(no sample)");
    f.text_lim(
        92,
        y2,
        if sname.is_empty() { "(unnamed)" } else { sname },
        if nsmp > 0 { LCYAN } else { DGRAY },
        16,
    );

    let smp = ins.samples.get(app.selected_sample);
    let y3 = y + 24;
    if let Some(s) = smp {
        let parts: [(String, u32); 4] = [
            (format!("VOL {}", hex(s.volume as u32, 2)), LGRAY),
            (format!(" FIN {}", hex(s.finetune as u8 as u32, 2)), LGRAY),
            (format!(" PAN {}", hex(s.panning as u32, 2)), LGRAY),
            (format!(" REL {}", hex(s.rel_note as u8 as u32, 2)), LGRAY),
        ];
        draw_parts_owned(f, 6, y3, &parts);
        let loop_txt = match s.loop_type {
            LoopType::None => "OFF".to_string(),
            LoopType::Forward => format!("F{:04X}+{:04X}", s.loop_start, s.loop_length),
            LoopType::PingPong => format!("P{:04X}+{:04X}", s.loop_start, s.loop_length),
        };
        let line4 = format!("LEN {:5}  LOOP {}", s.data.len(), loop_txt);
        f.text_lim(6, y3 + 10, &line4, LGRAY, 27);
    } else if let Some(patch) = &ins.synth {
        f.text_lim(
            6,
            y3,
            &format!("{} live synth", patch.engine_label()),
            ACID_TEXT,
            27,
        );
        f.text_lim(6, y3 + 10, "Edit on ACID: Ctrl+Shift+A", DGRAY, 27);
    } else {
        f.text(6, y3, "No sample in this instrument", DGRAY);
    }

    // Mini envelope graph + waveform preview.
    let gy = 74;
    let gh = 48;
    let gx1 = 6;
    let gw = 104;
    let gx2 = 114;
    for (gx, _) in [(gx1, 0), (gx2, 1)] {
        f.fill(gx, gy, gw, gh, SCOPE_BG);
        f.rect(gx, gy, gw, gh, PANEL_LINE_DIM);
    }
    // Envelope preview
    let max_tick = env_graph_ticks(ins);
    let draw_mini_env = |f: &mut Frame, env: &Envelope, color: u32| {
        if env.points.is_empty() {
            return;
        }
        let c = if env.enabled() { color } else { DGRAY };
        let mut prev: Option<(i32, i32)> = None;
        for &(tx, val) in &env.points {
            let (px, py) = env_point_px(max_tick, gx1, gy, gw, gh, tx as i32, val as i32);
            if let Some((ox, oy)) = prev {
                f.line(ox, oy, px, py, c);
            }
            f.fill(px - 1, py - 1, 3, 3, c);
            prev = Some((px, py));
        }
    };
    draw_mini_env(f, &ins.vol_env, LGREEN);
    // Pan env needs its own coordinate closure; redo inline.
    if !ins.pan_env.points.is_empty() {
        let c = if ins.pan_env.enabled() { YELLOW } else { DGRAY };
        let mut prev: Option<(i32, i32)> = None;
        for &(tx, val) in &ins.pan_env.points {
            let (px, py) = env_point_px(max_tick, gx1, gy, gw, gh, tx as i32, val as i32);
            if let Some((ox, oy)) = prev {
                f.line(ox, oy, px, py, c);
            }
            f.fill(px - 1, py - 1, 3, 3, c);
            prev = Some((px, py));
        }
    }
    // Waveform preview
    if let Some(s) = smp {
        if !s.data.is_empty() {
            draw_waveform_view(
                f,
                gx2 + 2,
                gy + 2,
                gw - 4,
                gh - 4,
                &s.data,
                None,
                LCYAN,
                false,
            );
        } else {
            f.text_center(gx2 + gw / 2, gy + gh / 2 - 4, "NO SAMPLE", DGRAY);
        }
    }

    // ---- Panel B: module + scope ---------------------------------------
    f.panel(224, DECK_Y, 208, DECK_H, "MODULE", YELLOW);
    let mname = if module.name.is_empty() {
        "(untitled)"
    } else {
        &module.name
    };
    f.text_lim(286, DECK_Y, mname, LCYAN, 17);
    let playing_song = eng.playing && matches!(eng.mode, PlayMode::Song | PlayMode::Jam);
    let disp_order = if playing_song {
        eng.song_pos
    } else {
        app.selected_order
            .min(module.orders.len().saturating_sub(1))
    };
    let disp_pat = if eng.playing {
        eng.pattern_index
    } else {
        module.pattern_for_order(disp_order)
    };
    let disp_rows = module.pattern_at(disp_pat).map(|p| p.rows).unwrap_or(64);
    let disp_row = if eng.playing { eng.row } else { app.cursor_row };
    let speed = if eng.playing {
        eng.speed
    } else {
        module.speed as u32
    };
    let bpm = if eng.playing {
        eng.bpm
    } else {
        module.bpm as u32
    };
    let gvol = if eng.playing { eng.global_volume } else { 64 };
    let my = DECK_Y + 12;
    draw_parts_owned(
        f,
        228,
        my,
        &[
            ("ORD ".into(), DGRAY),
            (hex(disp_order as u32, 2), YELLOW),
            ("/".into(), DGRAY),
            (hex(module.orders.len() as u32, 2), LGRAY),
            ("  PAT ".into(), DGRAY),
            (hex(disp_pat as u32, 2), YELLOW),
        ],
    );
    draw_parts_owned(
        f,
        228,
        my + 11,
        &[
            ("ROW ".into(), DGRAY),
            (hex(disp_row as u32, 2), WHITE),
            ("/".into(), DGRAY),
            (hex(disp_rows as u32, 2), LGRAY),
            (" SPD ".into(), DGRAY),
            (hex(speed, 2), YELLOW),
            (" BPM ".into(), DGRAY),
            (format!("{:03}", bpm), YELLOW),
        ],
    );
    draw_parts_owned(
        f,
        228,
        my + 22,
        &[
            ("CH ".into(), DGRAY),
            (hex(module.channels as u32, 2), WHITE),
            (" GVOL ".into(), DGRAY),
            (hex(gvol as u32, 2), YELLOW),
            ("  ".into(), DGRAY),
            (
                if module.linear() {
                    "LINEAR".into()
                } else {
                    "AMIGA".into()
                },
                LCYAN,
            ),
        ],
    );
    let secs = if eng.playing {
        eng.elapsed_seconds
    } else {
        0.0
    };
    let mm = (secs / 60.0) as u32;
    let ss = (secs % 60.0) as u32;
    draw_parts_owned(
        f,
        228,
        my + 33,
        &[
            ("TIME ".into(), DGRAY),
            (format!("{:02}:{:02}", mm, ss), WHITE),
            ("  ORD ".into(), DGRAY),
            (
                format!("{:02X}/{:02X}", disp_order, module.orders.len()),
                LCYAN,
            ),
        ],
    );
    // Master scope
    let sx = 228;
    let sy = 72;
    let sw = 200;
    let sh = 46;
    spot(spots, sx, sy, sw, sh, Action::DeckScopeToggle);
    if app.deck_spectrum {
        visualizer::draw_spectrum(f, &app.vis, sx + 1, sy + 1, sw - 2, sh - 2, false);
        f.rect(sx, sy, sw, sh, PANEL_LINE_DIM);
        f.text(sx + 3, sy + 2, "SPECTRUM", DGRAY);
    } else {
        f.fill(sx, sy, sw, sh, SCOPE_BG);
        f.rect(sx, sy, sw, sh, PANEL_LINE_DIM);
        f.hline(sx + 1, sy + sh / 2, sw - 2, 0x14243C);
        for k in 1..4 {
            f.vline(sx + k * sw / 4, sy + 1, sh - 2, 0x101A2C);
        }
        if eng.playing {
            let mut prev: Option<(i32, i32)> = None;
            for i in 0..sw - 2 {
                // Show the most recent sw-2 samples from the ring buffer.
                let back = (sw - 3 - i) as usize;
                let idx = (eng.scope_pos + SCOPE_LEN * 2 - back) % SCOPE_LEN;
                let v = eng.scope[idx].clamp(-1.0, 1.0);
                let py = sy + sh / 2 - (v * (sh as f32 / 2.0 - 2.0)) as i32;
                let px = sx + 1 + i;
                if let Some((ox, oy)) = prev {
                    f.line(ox, oy, px, py, LGREEN);
                }
                prev = Some((px, py));
            }
        } else {
            f.hline(sx + 1, sy + sh / 2, sw - 2, DGRAY);
        }
        f.text(sx + 3, sy + 2, "SCOPE", DGRAY);
    }

    // ---- Panel C left: deck order list ---------------------------------
    let ox = 432;
    let ow = 104;
    f.panel(ox, DECK_Y, ow, DECK_H, "ORDER", YELLOW);
    let total = module.orders.len();
    let visible = DECK_ORDER_VISIBLE;
    let playing_order = if playing_song {
        Some(eng.song_pos)
    } else {
        None
    };
    let mut scroll = app.deck_order_scroll.min(total.saturating_sub(visible));
    let ensure = |s: &mut usize, idx: usize| {
        if idx < *s {
            *s = idx;
        } else if idx >= *s + visible {
            *s = idx + 1 - visible;
        }
    };
    ensure(&mut scroll, app.selected_order.min(total.saturating_sub(1)));
    if let Some(po) = playing_order {
        if app.follow_playback {
            ensure(&mut scroll, po);
        }
    }
    for i in 0..visible {
        let oi = scroll + i;
        if oi >= total {
            break;
        }
        let ry = DECK_ORDER_Y + i as i32 * DECK_ORDER_ROW_H;
        let sel = oi == app.selected_order;
        let play = playing_order == Some(oi);
        let bg = if play {
            PLAY_BG
        } else if sel {
            CURSOR_BG
        } else {
            PANEL_BG
        };
        f.fill(ox + 2, ry, ow - 12, DECK_ORDER_ROW_H, bg);
        let pat = module.orders[oi];
        let txt = format!("{:02X} P{:02X}", oi, pat);
        f.text(ox + 5, ry, &txt, if play || sel { YELLOW } else { LGRAY });
        if play {
            f.text(ox + ow - 12, ry, "*", WHITE);
        }
        spot(
            spots,
            ox + 2,
            ry,
            ow - 10,
            DECK_ORDER_ROW_H,
            Action::OrderSelect(oi),
        );
    }
    f.scrollbar_v(
        DECK_ORDER_SCROLL_X,
        DECK_ORDER_SCROLL_Y,
        DECK_ORDER_SCROLL_W,
        DECK_ORDER_SCROLL_H,
        total,
        visible,
        scroll,
    );

    // ---- Panel C right: channels / VU ----------------------------------
    let cx = 536;
    let cw = MAIN_W - cx - 4;
    let total_ch = module.channels.max(1);
    let pages = total_ch.div_ceil(DECK_CH_VISIBLE).max(1);
    let page = app.ch_page.min(pages - 1);
    let first_ch = page * DECK_CH_VISIBLE;
    let shown = (total_ch - first_ch).min(DECK_CH_VISIBLE);
    let ch_title = if pages > 1 {
        format!("CH {}-{}/{}", first_ch + 1, first_ch + shown, total_ch)
    } else {
        "CHANNELS".to_string()
    };
    f.panel(cx, DECK_Y, cw, DECK_H, &ch_title, YELLOW);
    for slot in 0..shown {
        let i = first_ch + slot;
        let ry = DECK_CH_Y + slot as i32 * DECK_CH_ROW_H;
        let muted = eng.is_muted_by_user(i);
        let soloed = eng.solo.get(i).copied().unwrap_or(false);
        if slot % 2 == 0 {
            f.fill(cx + 2, ry, cw - 4, DECK_CH_ROW_H, 0x060C1C);
        }
        let num_col = if eng.mute.get(i).copied().unwrap_or(false) {
            RED
        } else if soloed {
            YELLOW
        } else {
            LBLUE
        };
        f.text(cx + 4, ry, &format!("{:02}", i + 1), num_col);
        let (ntxt, ncol) = if eng.playing && eng.channel_is_active(i) {
            let n = eng.channel_note(i);
            if n > 0 && n < NOTE_OFF {
                (note_to_string(n), LGRAY)
            } else {
                ("...".into(), DGRAY)
            }
        } else {
            ("...".into(), DGRAY)
        };
        f.text(cx + 20, ry, &ntxt, ncol);
        let level = if eng.playing && !muted {
            eng.vu_l[i].max(eng.vu_r[i])
        } else {
            0.0
        };
        f.vu_bar(cx + 48, ry + 1, cx + cw - 5, level, true);
        spot(
            spots,
            cx + 2,
            ry,
            cw - 4,
            DECK_CH_ROW_H,
            Action::ChannelMute(i),
        );
    }
}

fn draw_tabs(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    f.fill(0, TABS_Y, MAIN_W, TABS_H, 0x000010);
    f.hline(0, TABS_Y + TABS_H - 1, MAIN_W, PANEL_LINE_DIM);
    let tabs: &[(Screen, &str, i32)] = &[
        (Screen::Pattern, "F2 PATTERN", 88),
        (Screen::Instrument, "F3 INST", 64),
        (Screen::Sample, "F4 SAMPLE", 80),
        (Screen::Orders, "F12 ORDERS", 88),
        (Screen::Arranger, "MATRIX", 52),
        (Screen::Jam, "JAM", 40),
        (Screen::Help, "MANUAL", 64),
        (Screen::Visualizer, "VIS", 40),
        (Screen::Beat, "BEAT", 40),
        (Screen::Acid, "ACID", 40),
    ];
    // Squeeze tab padding when the row would crowd out the info text.
    let natural: i32 = tabs.iter().map(|t| t.2 + 1).sum();
    let budget = MAIN_W - 4 - 2 - 18 * 8;
    let extra = tabs
        .iter()
        .map(|t| t.2 - (t.1.chars().count() as i32 * 8 + 4))
        .sum::<i32>();
    let cut = (natural - budget).clamp(0, extra.max(0));
    let mut x = 2;
    for &(scr, label, w) in tabs {
        let slack = w - (label.chars().count() as i32 * 8 + 4);
        let w = w - if extra > 0 { cut * slack / extra } else { 0 };
        f.button(
            x,
            TABS_Y + 1,
            w,
            TABS_H - 2,
            label,
            LGRAY,
            0x000028,
            app.screen == scr,
        );
        spot(spots, x, TABS_Y + 1, w, TABS_H - 2, Action::Tab(scr));
        x += w + 1;
    }
    let module = &eng.module;
    let info = match app.screen {
        Screen::Pattern => {
            let pat_idx = app.current_pattern_index(module);
            let rows = module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
            format!(
                "P{:02X} R{:02X} C{} O{} {}",
                pat_idx,
                app.cursor_row.min(rows.saturating_sub(1)),
                app.cursor_channel + 1,
                app.octave,
                if app.edit_mode { "EDIT" } else { "JAZZ" }
            )
        }
        Screen::Instrument => {
            let n = module
                .instruments
                .get((app.selected_instrument - 1) as usize)
                .map(|i| i.samples.len())
                .unwrap_or(0);
            format!(
                "INS {:02X} S{}/{} {}",
                app.selected_instrument,
                if n == 0 { 0 } else { app.selected_sample + 1 },
                n,
                match app.env_edit {
                    EnvKind::Vol => "VOL",
                    EnvKind::Pan => "PAN",
                }
            )
        }
        Screen::Sample => {
            let s = module
                .instruments
                .get((app.selected_instrument - 1) as usize)
                .and_then(|i| i.samples.get(app.selected_sample));
            let n = module
                .instruments
                .get((app.selected_instrument - 1) as usize)
                .map(|i| i.samples.len())
                .unwrap_or(0);
            match s {
                Some(s) => format!(
                    "I{:02X} S{}/{} {}FR",
                    app.selected_instrument,
                    app.selected_sample + 1,
                    n,
                    s.data.len()
                ),
                None => format!("I{:02X} S0/{}", app.selected_instrument, n),
            }
        }
        Screen::Orders => format!(
            "SNG {:02X} ORD {:02X} PAT",
            module.orders.len(),
            module.patterns.len()
        ),
        Screen::Arranger => format!(
            "SLOT {:02X}/{:02X} OVR {:02X}",
            app.selected_order
                .min(module.orders.len().saturating_sub(1)),
            module.orders.len(),
            module.arranger_override_count()
        ),
        Screen::Jam => {
            let total = module.orders.len().max(1);
            let pages = app.jam_page_count(total);
            format!(
                "JAM PG {}/{} CLIPS {}",
                app.jam_page.min(pages - 1) + 1,
                pages,
                total
            )
        }
        Screen::Help => format!("LoomTrak {}", env!("CARGO_PKG_VERSION")),
        Screen::Visualizer => format!("CRT {}", app.crt.label()),
        Screen::Beat => beat::tab_info(app, eng),
        Screen::Acid => acid_lab::tab_info(app, eng),
        Screen::Tutorial => {
            let total = tutorial::step_count();
            format!(
                "GUIDE {:02}/{:02}",
                app.tutorial_step.min(total.saturating_sub(1)) + 1,
                total
            )
        }
    };
    // Keep the readout clear of the tab buttons.
    let room = ((MAIN_W - 4 - (x + 4)) / 8).clamp(0, 18) as usize;
    let info = take_chars(&info, room);
    let ix = MAIN_W - 4 - info.chars().count() as i32 * 8;
    f.text(ix, TABS_Y + 4, &info, LGRAY);
}

fn draw_status(f: &mut Frame, app: &App, eng: &Engine) {
    f.fill(0, STATUS_Y, SCREEN_W as i32, STATUS_H, 0x000044);
    f.hline(0, STATUS_Y, SCREEN_W as i32, PANEL_LINE);
    let default_hint = match app.screen {
        Screen::Pattern => "Enter FX  Space Edit  Ctrl+1-9 Step  Ctrl+R Rec  Ins=Line",
        Screen::Instrument => "Piano keys/Space preview. Starter Kit / Sound Lab.",
        Screen::Sample => "Piano keys/Space preview. Drag wave=select; top lane=loop.",
        Screen::Orders => "Up/Dn order  Left/Right pattern  Ins/Del add/remove",
        Screen::Arranger => "Enter pick  Del prim  O off  Ins +slot  U new pat  Ctrl+Del -slot",
        Screen::Jam => "Space play/stop  Enter launch  Click=queue  Shift+click=now",
        Screen::Help => "F2-F4 editors  F12 Orders  F9 Open  F10 Save  F11 Export",
        Screen::Tutorial => "Left/Right lessons  Enter next  Esc exit  Ctrl+T tour",
        Screen::Visualizer => "Click scope=mute  Ctrl+G CRT  Ctrl+Shift+G skin  F5 play",
        Screen::Beat => beat::STATUS_HINT,
        Screen::Acid => acid_lab::STATUS_HINT,
    };
    let (msg, msg_col) = if let Some(m) = app.status_message() {
        (take_chars(m, 58), YELLOW)
    } else {
        (default_hint.to_string(), LGRAY)
    };
    f.text(6, STATUS_Y + 4, &msg, msg_col);

    let right = match app.screen {
        Screen::Pattern => {
            let scope = match app.copy_scope {
                CopyScope::All => String::new(),
                s => format!(" CP:{}", s.label()),
            };
            format!(
                "OCT{} CH{:02} INS{:02X} STEP{} {}{}{}",
                app.octave,
                app.cursor_channel + 1,
                app.selected_instrument,
                app.edit_step,
                if app.edit_mode { "EDIT" } else { "JAZZ" },
                if app.live_record { " REC" } else { "" },
                scope
            )
        }
        Screen::Instrument | Screen::Sample => {
            let n = eng
                .module
                .instruments
                .get((app.selected_instrument - 1) as usize)
                .map(|i| i.samples.len())
                .unwrap_or(0);
            format!(
                "INS{:02X} SMP{}/{}",
                app.selected_instrument,
                if n == 0 { 0 } else { app.selected_sample + 1 },
                n
            )
        }
        Screen::Orders => format!(
            "ORD {:02X}/{:02X}",
            app.selected_order,
            eng.module.orders.len()
        ),
        Screen::Arranger => format!(
            "SLOT {:02X}/{:02X} CH{:02X}",
            app.selected_order
                .min(eng.module.orders.len().saturating_sub(1)),
            eng.module.orders.len(),
            app.cursor_channel + 1
        ),
        Screen::Jam => {
            let total = eng.module.orders.len().max(1);
            let pages = app.jam_page_count(total);
            format!(
                "JAM {:02X}/{:02X} PG {}/{}",
                app.selected_order.min(total - 1),
                total,
                app.jam_page.min(pages - 1) + 1,
                pages
            )
        }
        Screen::Help => "Ctrl+T guided tour".to_string(),
        Screen::Visualizer => format!(
            "CRT {} {}",
            app.crt.label(),
            if app.crt.enabled && app.crt_factor >= 2 {
                "2X"
            } else {
                "1X"
            }
        ),
        Screen::Beat => beat::status_right(app, eng),
        Screen::Acid => acid_lab::status_right(app, eng),
        Screen::Tutorial => {
            let total = tutorial::step_count();
            format!(
                "TOUR {:02}/{:02}",
                app.tutorial_step.min(total.saturating_sub(1)) + 1,
                total
            )
        }
    };
    let right = take_chars(&right, 48);
    let rx = SCREEN_W as i32 - 6 - right.chars().count() as i32 * 8;
    f.text(rx, STATUS_Y + 4, &right, LCYAN);
}

// ---------------------------------------------------------------------------
// Waveform / envelope drawing helpers
// ---------------------------------------------------------------------------

fn draw_waveform_view(
    f: &mut Frame,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    data: &[f32],
    selection: Option<(usize, usize)>,
    color: u32,
    highlight_selection: bool,
) {
    if data.is_empty() || w <= 0 || h <= 0 {
        return;
    }
    let len = data.len();
    let cy = y + h / 2;
    let amp = (h as f32 / 2.0 - 1.0).max(1.0);
    let sel = selection.filter(|(a, b)| b > a && *b <= len);
    for px in 0..w {
        let start = (px as usize * len) / w as usize;
        let mut end = ((px as usize + 1) * len) / w as usize;
        if end <= start {
            end = (start + 1).min(len);
        }
        if start >= len {
            break;
        }
        let mut mn = f32::INFINITY;
        let mut mx = f32::NEG_INFINITY;
        for &v in &data[start..end.min(len)] {
            if v < mn {
                mn = v;
            }
            if v > mx {
                mx = v;
            }
        }
        if !mn.is_finite() {
            continue;
        }
        let y0 = cy - (mx.clamp(-1.0, 1.0) * amp).round() as i32;
        let y1 = cy - (mn.clamp(-1.0, 1.0) * amp).round() as i32;
        let mut c = color;
        if highlight_selection {
            if let Some((a, b)) = sel {
                if start < b && end > a {
                    c = YELLOW;
                }
            }
        }
        let (ya, yb) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        f.vline(x + px, ya, yb - ya + 1, c);
    }
}

fn draw_env_curve(
    f: &mut Frame,
    gx: i32,
    gy: i32,
    gw: i32,
    gh: i32,
    ticks: i32,
    env: &Envelope,
    kind: EnvKind,
    active: bool,
    sel_point: Option<usize>,
) {
    if env.points.is_empty() {
        return;
    }
    let base = match kind {
        EnvKind::Vol => {
            if env.enabled() {
                LGREEN
            } else {
                DGRAY
            }
        }
        EnvKind::Pan => {
            if env.enabled() {
                YELLOW
            } else {
                BROWN
            }
        }
    };
    let c = if active {
        base
    } else if env.enabled() {
        base
    } else {
        DGRAY
    };
    // Loop bracket.
    if env.loop_enabled()
        && (env.loop_start as usize) < env.points.len()
        && (env.loop_end as usize) < env.points.len()
    {
        let a = env.points[env.loop_start as usize];
        let b = env.points[env.loop_end as usize];
        let (ax, _) = env_point_px(ticks, gx, gy, gw, gh, a.0 as i32, a.1 as i32);
        let (bx, _) = env_point_px(ticks, gx, gy, gw, gh, b.0 as i32, b.1 as i32);
        let by = gy + gh - 4;
        f.hline(
            ax,
            by,
            (bx - ax).max(1),
            if active { LCYAN } else { 0x226677 },
        );
        f.vline(ax, by - 3, 4, if active { LCYAN } else { 0x226677 });
        f.vline(bx, by - 3, 4, if active { LCYAN } else { 0x226677 });
    }
    // Sustain marker.
    if env.sustain_enabled() && (env.sustain as usize) < env.points.len() {
        let p = env.points[env.sustain as usize];
        let (px, _) = env_point_px(ticks, gx, gy, gw, gh, p.0 as i32, p.1 as i32);
        f.text(px - 3, gy + 1, "S", if active { LBLUE } else { 0x336688 });
    }
    // Curve segments.
    let mut prev: Option<(i32, i32)> = None;
    for &(tx, val) in &env.points {
        let (px, py) = env_point_px(ticks, gx, gy, gw, gh, tx as i32, val as i32);
        if let Some((ox, oy)) = prev {
            f.line(ox, oy, px, py, c);
        }
        prev = Some((px, py));
    }
    for (i, &(tx, val)) in env.points.iter().enumerate() {
        let (px, py) = env_point_px(ticks, gx, gy, gw, gh, tx as i32, val as i32);
        let is_sel = active && sel_point == Some(i);
        f.fill(px - 2, py - 2, 5, 5, c);
        if is_sel {
            f.rect(px - 4, py - 4, 9, 9, WHITE);
            f.fill(px - 1, py - 1, 3, 3, YELLOW);
        } else {
            f.fill(px - 1, py - 1, 3, 3, BLACK);
        }
    }
}

fn num_value_string(app: &App, eng: &Engine, field: NumField, digits: usize) -> String {
    let v = app.num_field_value(eng, field);
    if field.is_signed_decimal() {
        format!("{}", v)
    } else if field.is_decimal() {
        format!("{}", v.max(0))
    } else if field == NumField::SmpFinetune {
        hex(v as u8 as u32, 2)
    } else {
        hex(v.max(0) as u32, digits)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_edit_field(
    f: &mut Frame,
    spots: &mut Vec<Hotspot>,
    app: &App,
    eng: &Engine,
    lx: i32,
    ly: i32,
    label: &str,
    bx: i32,
    by: i32,
    bw: i32,
    field: NumField,
    digits: usize,
) {
    f.text(lx, ly, label, DGRAY);
    let active = app.selected_field == Some(field);
    let bg = if active { CURSOR_BG } else { BLACK };
    f.fill(bx, by, bw, 10, bg);
    f.rect(bx, by, bw, 10, if active { YELLOW } else { PANEL_LINE_DIM });
    let max_chars = ((bw - 3) / 8).max(1) as usize;
    let txt = if active
        && app
            .num_edit
            .as_ref()
            .map(|e| e.field == field && e.len > 0)
            .unwrap_or(false)
    {
        app.num_edit.as_ref().unwrap().as_string()
    } else {
        num_value_string(app, eng, field, digits)
    };
    f.text_lim(
        bx + 2,
        by + 1,
        &txt,
        if active { YELLOW } else { WHITE },
        max_chars,
    );
    let hx0 = lx.min(bx);
    let hx1 = bx + bw;
    spot(
        spots,
        hx0 - 1,
        by - 2,
        hx1 - hx0 + 2,
        14,
        Action::NumFieldSelect(field),
    );
}

// ---------------------------------------------------------------------------
// Pattern editor
// ---------------------------------------------------------------------------

fn draw_pattern(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    // Header strip.
    f.fill(0, PAT_HEADER_Y, MAIN_W, PAT_HEADER_H, 0x00002A);
    f.hline(0, PAT_HEADER_Y + PAT_HEADER_H - 1, MAIN_W, PANEL_LINE);
    f.text(0, PAT_HEADER_Y + 1, "ROW", LBLUE);
    let ch_count = module.channels.min(PAT_VISIBLE_CHANNELS);
    for slot in 0..ch_count {
        let ch = app.scroll_channel + slot;
        if ch >= module.channels {
            break;
        }
        let x = PAT_GUTTER + slot as i32 * PAT_CELL_W;
        let active = ch == app.cursor_channel;
        f.text(
            x + 3,
            PAT_HEADER_Y + 1,
            &format!("CH{:02}", ch + 1),
            if active { YELLOW } else { LBLUE },
        );
        let header_slot = app
            .selected_order
            .min(module.orders.len().saturating_sub(1));
        let lane = module.lane_ref(header_slot, ch);
        if !matches!(lane, LaneRef::Primary) {
            let (label, col) = match lane {
                LaneRef::Off => ("OFF".to_string(), LRED),
                LaneRef::Pattern(p) => (format!("P{:02X}", p), YELLOW),
                LaneRef::Primary => (String::new(), LGRAY),
            };
            f.text(x + 44, PAT_HEADER_Y + 1, &label, col);
        } else if eng.mute.get(ch).copied().unwrap_or(false) {
            f.text(x + 44, PAT_HEADER_Y + 1, "MUTE", RED);
        } else {
            let level = if eng.playing {
                eng.vu_l[ch].max(eng.vu_r[ch])
            } else {
                0.0
            };
            for j in 0..5 {
                let on = level * 5.0 > j as f32 + 0.05;
                let c = if on {
                    if j >= 4 {
                        LRED
                    } else if j >= 3 {
                        YELLOW
                    } else {
                        LGREEN
                    }
                } else {
                    0x224466
                };
                f.text(
                    x + 40 + j * 7,
                    PAT_HEADER_Y + 1,
                    if on { "█" } else { "░" },
                    c,
                );
            }
        }
    }
    let pat_idx = app.current_pattern_index(module);
    let Some(pat) = module.pattern_at(pat_idx) else {
        f.text_center(MAIN_W / 2, 240, "Empty pattern", DGRAY);
        draw_pattern_toolbar(f, app, spots);
        draw_pattern_channel_bar(f, app, module);
        return;
    };
    let rows = pat.rows;
    let playing_here = eng.playing && eng.pattern_index == pat_idx;
    let sel_bounds = app.pattern_sel.map(|s| s.bounds());

    // Centered smooth follow: the active row stays centered while the pattern
    // stream (including neighboring orders/patterns, drawn dimmed) rotates
    // continuously through the playhead band.
    let centered_follow = playing_here && app.follow_playback;
    let progress = if eng.paused { 0.0 } else { eng.row_progress() };
    let (view_top, row_px) = if centered_follow {
        crate::ui::layout::centered_scroll_origin(eng.row, progress)
    } else {
        (app.scroll_row as i32, 0)
    };
    let play_band_y = if playing_here {
        let play_pos = eng.row as f32 + progress;
        let scroll_f = view_top as f32 + row_px as f32 / PAT_ROW_H as f32;
        Some(PAT_ROWS_Y + ((play_pos - scroll_f) * PAT_ROW_H as f32).round() as i32)
    } else {
        None
    };
    let (prev_pat_idx, next_pat_idx) = if centered_follow {
        match eng.mode {
            PlayMode::Pattern | PlayMode::Jam => (Some(pat_idx), Some(pat_idx)),
            PlayMode::Song => {
                let orders = &module.orders;
                if orders.is_empty() {
                    (None, None)
                } else {
                    let len = orders.len();
                    let pos = eng.song_pos.min(len - 1);
                    let restart = (module.restart_pos as usize).min(len - 1);
                    let prev_pos = if pos > 0 {
                        Some(pos - 1)
                    } else if restart == 0 {
                        Some(len - 1)
                    } else {
                        None
                    };
                    let next_pos = if pos + 1 < len {
                        Some(pos + 1)
                    } else {
                        Some(restart)
                    };
                    let resolve = |op: Option<usize>| {
                        op.and_then(|p| {
                            let pi = orders[p] as usize;
                            module.pattern_at(pi).filter(|p| p.rows > 0).map(|_| pi)
                        })
                    };
                    (resolve(prev_pos), resolve(next_pos))
                }
            }
        }
    } else {
        (None, None)
    };
    let band_active = play_band_y.is_some();
    let draw_rows = PAT_VISIBLE_ROWS + usize::from(row_px > 0);
    f.set_clip(0, PAT_ROWS_Y, MAIN_W, PAT_VISIBLE_ROWS as i32 * PAT_ROW_H);

    for vis in 0..draw_rows {
        let gidx = view_top + vis as i32;
        let (src_pat_idx, row, adjacent) = if gidx >= 0 && (gidx as usize) < rows {
            (pat_idx, gidx as usize, false)
        } else if gidx < 0 {
            let Some(pp_idx) = prev_pat_idx else {
                continue;
            };
            let Some(pp) = module.pattern_at(pp_idx) else {
                continue;
            };
            if pp.rows == 0 {
                continue;
            }
            (pp_idx, gidx.rem_euclid(pp.rows as i32) as usize, true)
        } else {
            let Some(np_idx) = next_pat_idx else {
                continue;
            };
            let Some(np) = module.pattern_at(np_idx) else {
                continue;
            };
            if np.rows == 0 {
                continue;
            }
            let rel = gidx - rows as i32;
            (np_idx, rel.rem_euclid(np.rows as i32) as usize, true)
        };
        let Some(src_pat) = module.pattern_at(src_pat_idx) else {
            continue;
        };
        let y = PAT_ROWS_Y + vis as i32 * PAT_ROW_H - row_px;
        let is_cursor_row = !adjacent && row == app.cursor_row;
        let row_bg = pattern_row_bg(adjacent, row, is_cursor_row);
        if is_cursor_row {
            f.fill(0, y, MAIN_W, PAT_ROW_H, row_bg);
            f.fill(0, y, PAT_GUTTER, PAT_ROW_H, BLACK);
        } else if row_bg != BLACK {
            f.fill(0, y, MAIN_W, PAT_ROW_H, row_bg);
        }
        fill_pattern_lane_stripes(f, app.scroll_channel, module.channels, y, PAT_ROW_H, row_bg);
        let mut row_glow = 0.0f32;
        if let Some(band_y) = play_band_y {
            let oy0 = y.max(band_y);
            let oy1 = (y + PAT_ROW_H).min(band_y + PAT_ROW_H);
            if oy1 > oy0 {
                f.fill(0, oy0, MAIN_W, oy1 - oy0, PLAY_ROW_BG);
                fill_pattern_lane_stripes(
                    f,
                    app.scroll_channel,
                    module.channels,
                    oy0,
                    oy1 - oy0,
                    PLAY_ROW_BG,
                );
                // Smooth illumination: as a row passes through the playhead
                // band it brightens gradually instead of switching abruptly.
                row_glow = (oy1 - oy0) as f32 / PAT_ROW_H as f32;
            }
        }
        let base_col = if adjacent {
            if row == 0 || row % 16 == 0 {
                0x4E6278
            } else if row % 4 == 0 {
                0x3E5064
            } else {
                0x334253
            }
        } else if row == 0 || row % 16 == 0 {
            YELLOW
        } else if row % 4 == 0 {
            LGRAY
        } else {
            DGRAY
        };
        let paused_line = playing_here && eng.paused && !adjacent && row == eng.row;
        let stopped_selected = !eng.playing && !adjacent && row == app.cursor_row;
        let row_col = if paused_line || stopped_selected {
            YELLOW
        } else if row_glow > 0.0 {
            mix_rgb(base_col, YELLOW, row_glow.sqrt() * PLAY_ROW_NUMBER_GLOW)
        } else {
            base_col
        };
        f.text(0, y + 1, &format!("{:03X}", row), row_col);

        for slot in 0..PAT_VISIBLE_CHANNELS {
            let ch = app.scroll_channel + slot;
            if ch >= module.channels {
                break;
            }
            let x0 = PAT_GUTTER + slot as i32 * PAT_CELL_W;
            let cell = src_pat.get(row, ch, module.channels);
            if !adjacent {
                if let Some((r0, r1, c0, c1)) = sel_bounds {
                    if row >= r0 && row <= r1 && ch >= c0 && ch <= c1 {
                        f.fill(x0 - 1, y, 82, PAT_ROW_H, 0x0D2B55);
                    }
                }
            }
            let mut chars = [' '; 10];
            let mut colors = [DGRAY; 10];
            // Note (cols 0..3)
            let nl = note_label(cell.note);
            for i in 0..3 {
                chars[i] = nl[i];
            }
            let ncol = if cell.note == 0 {
                DGRAY
            } else if cell.note == NOTE_OFF {
                LRED
            } else {
                WHITE
            };
            for c in colors.iter_mut().take(3) {
                *c = ncol;
            }
            // Instrument (cols 3..5)
            let il = cell.instrument_label();
            chars[3] = il[0];
            chars[4] = il[1];
            let icol = if cell.instrument == 0 { DGRAY } else { YELLOW };
            colors[3] = icol;
            colors[4] = icol;
            // Volume (cols 5..7)
            let vl = cell.volume_label();
            chars[5] = vl[0];
            chars[6] = vl[1];
            let vcol = if cell.volume == 0 { DGRAY } else { LCYAN };
            colors[5] = vcol;
            colors[6] = vcol;
            // Effect + param (cols 7..10)
            if cell.has_effect() {
                let el = cell.effect_label();
                chars[7] = el[0];
                chars[8] = el[1];
                chars[9] = el[2];
                colors[7] = LMAGENTA;
                colors[8] = LGRAY;
                colors[9] = LGRAY;
            } else {
                chars[7] = '.';
                chars[8] = '.';
                chars[9] = '.';
                colors[7] = DGRAY;
                colors[8] = DGRAY;
                colors[9] = DGRAY;
            }

            let cursor_col = if !adjacent && row == app.cursor_row && ch == app.cursor_channel {
                Some(match app.cursor_pos {
                    0 => 0,
                    1 => 3,
                    2 => 4,
                    3 => 5,
                    4 => 6,
                    5 => 7,
                    6 => 8,
                    _ => 9,
                })
            } else {
                None
            };

            for c in 0..10 {
                let highlighted = match cursor_col {
                    Some(0) if app.cursor_pos == 0 => c < 3,
                    Some(cc) => c == cc,
                    None => false,
                };
                let content = chars[c] != ' ' && (colors[c] != DGRAY || highlighted);
                let mut fg = if highlighted {
                    if chars[c] == '.' {
                        LGRAY
                    } else {
                        YELLOW
                    }
                } else {
                    colors[c]
                };
                if adjacent {
                    fg = adjacent_color(chars[c], fg);
                    if band_active && content && row_glow > 0.0 {
                        let lit = row_glow.sqrt() * 0.8;
                        fg = mix_rgb(fg, PLAY_GLOW_COLOR, lit);
                    }
                } else if band_active && content {
                    // During playback, unplayed row text is dimmed 20% so the
                    // playhead-lit rows stand out more. As a row passes through
                    // the band it transitions smoothly from dimmed to warm-lit.
                    let lit = if row_glow > 0.0 {
                        row_glow.sqrt() * 0.9
                    } else {
                        0.0
                    };
                    if !highlighted {
                        fg = mix_rgb(fg, BLACK, 0.2 * (1.0 - lit));
                    }
                    if lit > 0.0 {
                        fg = mix_rgb(fg, PLAY_GLOW_COLOR, lit);
                    }
                }
                let bg = if highlighted { Some(CURSOR_BG) } else { None };
                f.glyph(x0 + c as i32 * 8, y + 1, chars[c], fg, bg, 1);
            }
        }
    }
    f.reset_clip();

    let border_col = if app.live_record {
        Some(LRED)
    } else if app.edit_mode {
        Some(0xCC8800)
    } else {
        None
    };
    if let Some(col) = border_col {
        f.rect(
            0,
            PAT_ROWS_Y - 1,
            MAIN_W,
            PAT_VISIBLE_ROWS as i32 * PAT_ROW_H + 2,
            col,
        );
    }

    // Row scrollbar on the right edge; click/drag is handled by input.
    f.scrollbar_v(
        PATTERN_ROWS_SCROLL_X,
        PAT_ROWS_Y,
        PATTERN_ROWS_SCROLL_W,
        PATTERN_ROWS_SCROLL_H,
        rows,
        PAT_VISIBLE_ROWS,
        app.scroll_row,
    );
    draw_pattern_toolbar(f, app, spots);
    draw_pattern_channel_bar(f, app, module);
}

fn pat_toolbar_button(
    f: &mut Frame,
    spots: &mut Vec<Hotspot>,
    x: i32,
    w: i32,
    label: &str,
    active: bool,
    tint: u8,
    action: Action,
) {
    let (bg, border, fg) = if active {
        match tint {
            1 => (0x660000, LRED, LRED),
            2 => (0x553300, 0xCC8800, YELLOW),
            _ => (CURSOR_BG, YELLOW, WHITE),
        }
    } else if tint == 3 {
        (0x000014, 0x182838, DGRAY)
    } else {
        (0x000044, PANEL_LINE_DIM, LGRAY)
    };
    let y = PAT_TOOLBAR_Y;
    f.fill(x, y, w, PAT_TOOLBAR_H, bg);
    f.rect(x, y, w, PAT_TOOLBAR_H, border);
    let tw = label.chars().count() as i32 * 8;
    if tw <= w - 2 {
        f.text(x + (w - tw) / 2, y + 1, label, fg);
    }
    spot(spots, x, y, w, PAT_TOOLBAR_H, action);
}

fn draw_pattern_toolbar(f: &mut Frame, app: &App, spots: &mut Vec<Hotspot>) {
    let y = PAT_TOOLBAR_Y;
    f.fill(0, y, MAIN_W, PAT_TOOLBAR_H, 0x000014);
    f.hline(0, y, MAIN_W, PANEL_LINE_DIM);
    let mut x = 2;
    pat_toolbar_button(f, spots, x, 46, "TOOLS", false, 0, Action::OpenPatternTools);
    x += 48;
    f.text(x, y + 1, "STEP", LBLUE);
    x += 34;
    pat_toolbar_button(f, spots, x, 12, "-", false, 0, Action::EditStepDec);
    x += 13;
    f.fill(x, y + 1, 18, PAT_TOOLBAR_H - 2, BLACK);
    f.rect(x, y + 1, 18, PAT_TOOLBAR_H - 2, PANEL_LINE_DIM);
    let step_txt = format!("{:>2}", app.edit_step);
    f.text(x + 1, y + 1, &step_txt, YELLOW);
    x += 19;
    pat_toolbar_button(f, spots, x, 12, "+", false, 0, Action::EditStepInc);
    x += 14;
    pat_toolbar_button(
        f,
        spots,
        x,
        42,
        "WRAP",
        app.pattern_wrap_next,
        0,
        Action::TogglePatternWrap,
    );
    x += 44;
    pat_toolbar_button(
        f,
        spots,
        x,
        36,
        "REC",
        app.live_record,
        1,
        Action::ToggleRecord,
    );
    x += 38;
    let cp_label = format!("CP:{}", app.copy_scope.short_label());
    pat_toolbar_button(
        f,
        spots,
        x,
        62,
        &cp_label,
        app.copy_scope != CopyScope::All,
        0,
        Action::CycleCopyScope,
    );
    x += 64;
    pat_toolbar_button(
        f,
        spots,
        x,
        44,
        "CHORD",
        app.chord_mode,
        0,
        Action::ToggleChordMode,
    );
    x += 46;
    pat_toolbar_button(
        f,
        spots,
        x,
        62,
        app.chord_name(),
        app.chord_mode,
        0,
        Action::CycleChordType,
    );
    x += 66;
    let edit_label = if app.edit_mode { "EDIT ON" } else { "EDIT OFF" };
    pat_toolbar_button(
        f,
        spots,
        x,
        68,
        edit_label,
        app.edit_mode,
        2,
        Action::ToggleEditMode,
    );
    x += 70;
    pat_toolbar_button(
        f,
        spots,
        x,
        38,
        "UNDO",
        false,
        if app.can_undo() { 0 } else { 3 },
        Action::Undo,
    );
    x += 40;
    pat_toolbar_button(
        f,
        spots,
        x,
        38,
        "REDO",
        false,
        if app.can_redo() { 0 } else { 3 },
        Action::Redo,
    );
    x += 40;
    let sel_txt = match app.pattern_sel {
        Some(sel) => {
            let (r0, r1, c0, c1) = sel.bounds();
            format!("SEL {}x{}", r1 - r0 + 1, c1 - c0 + 1)
        }
        None => "SEL --".to_string(),
    };
    f.text(x + 4, y + 1, &sel_txt, DGRAY);
}

/// Horizontal channel scrollbar under the pattern rows: `< CH 01-07/16 [thumb] >`.
/// Clicking the arrows steps one channel, clicking the track jumps, and the
/// thumb can be dragged.
fn draw_pattern_channel_bar(f: &mut Frame, app: &App, module: &Module) {
    let y = PAT_SCROLL_Y;
    f.fill(0, y, MAIN_W, PAT_SCROLL_H, 0x000014);
    f.hline(0, y, MAIN_W, PANEL_LINE_DIM);
    let total = module.channels.max(1);
    let max_scroll = total.saturating_sub(PAT_VISIBLE_CHANNELS);
    let enabled = max_scroll > 0;
    let shown = PAT_VISIBLE_CHANNELS.min(total);
    let scroll = app.scroll_channel.min(max_scroll);
    let first = scroll + 1;
    let last = (first + shown - 1).min(total);

    if enabled {
        f.fill(
            PAT_CH_ARROW_L_X,
            y + 1,
            PAT_CH_ARROW_W,
            PAT_SCROLL_H - 2,
            0x000044,
        );
        f.fill(
            PAT_CH_ARROW_R_X,
            y + 1,
            PAT_CH_ARROW_W,
            PAT_SCROLL_H - 2,
            0x000044,
        );
    }
    let left_col = if enabled && scroll > 0 { WHITE } else { DGRAY };
    let right_col = if enabled && scroll < max_scroll {
        WHITE
    } else {
        DGRAY
    };
    f.text(PAT_CH_ARROW_L_X + 3, y + 1, "<", left_col);
    f.text(PAT_CH_ARROW_R_X + 3, y + 1, ">", right_col);
    f.text(
        PAT_CH_LABEL_X,
        y + 1,
        &format!("CH {:02}-{:02}/{:02}", first, last, total),
        if enabled { LBLUE } else { DGRAY },
    );

    let ty = y + 2;
    let th = PAT_SCROLL_H - 4;
    f.fill(PAT_CH_TRACK_X, ty, PAT_CH_TRACK_W, th, 0x060A14);
    f.rect(PAT_CH_TRACK_X, ty, PAT_CH_TRACK_W, th, PANEL_LINE_DIM);
    let (tx, tw) = pat_channel_thumb(scroll, total);
    if enabled {
        let col = if app.pat_ch_drag.is_some() {
            WHITE
        } else {
            0x3A78C2
        };
        f.fill(tx, ty + 1, tw, th - 2, col);
        if tw > 3 {
            f.vline(tx, ty + 1, th - 2, LBLUE);
            f.vline(tx + tw - 1, ty + 1, th - 2, 0x1A3A66);
        }
    } else {
        f.fill(tx, ty + 1, tw, th - 2, 0x1A2A44);
    }
}

// ---------------------------------------------------------------------------
// Instrument editor
// ---------------------------------------------------------------------------

fn draw_instrument(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    let ins_num = app.current_instrument_number();
    let ins = &module.instruments[(ins_num - 1) as usize];

    // Left panel.
    f.fill(2, 145, 318, 241, PANEL_BG);
    f.rect(2, 145, 318, 241, PANEL_LINE);
    f.text(8, 150, &format!("INSTRUMENT {:02X}/80", ins_num), YELLOW);
    f.button(250, 148, 64, 12, "Rename", LGRAY, 0x000066, false);
    spot(spots, 250, 148, 64, 12, Action::RenameInstrument);
    let iname = if ins.name.is_empty() {
        "(unnamed)"
    } else {
        &ins.name
    };
    f.text_lim(
        146,
        150,
        iname,
        if ins.name.is_empty() { DGRAY } else { WHITE },
        12,
    );

    // Envelope selector / flags.
    let (env_flags, env_pts_len) = {
        let env = app.active_env(ins);
        (env.flags, env.points.len())
    };
    let by = 163;
    f.button(
        8,
        by,
        40,
        14,
        "VOL",
        WHITE,
        0x000066,
        app.env_edit == EnvKind::Vol,
    );
    spot(spots, 8, by, 40, 14, Action::EnvSelect(EnvKind::Vol));
    f.button(
        50,
        by,
        40,
        14,
        "PAN",
        WHITE,
        0x000066,
        app.env_edit == EnvKind::Pan,
    );
    spot(spots, 50, by, 40, 14, Action::EnvSelect(EnvKind::Pan));
    f.button(96, by, 40, 14, "ON", LGRAY, 0x000066, env_flags & 1 != 0);
    spot(
        spots,
        96,
        by,
        40,
        14,
        Action::EnvToggle(app.env_edit, EnvelopeFlag::On as u8),
    );
    f.button(138, by, 44, 14, "SUS", LGRAY, 0x000066, env_flags & 2 != 0);
    spot(
        spots,
        138,
        by,
        44,
        14,
        Action::EnvToggle(app.env_edit, EnvelopeFlag::Sustain as u8),
    );
    f.button(184, by, 48, 14, "LOOP", LGRAY, 0x000066, env_flags & 4 != 0);
    spot(
        spots,
        184,
        by,
        48,
        14,
        Action::EnvToggle(app.env_edit, EnvelopeFlag::Loop as u8),
    );
    f.text(242, by + 3, &format!("PTS {}/12", env_pts_len), LBLUE);

    // Envelope graph.
    let gx = INS_GRAPH_X;
    let gy = INS_GRAPH_Y;
    let gw = INS_GRAPH_W;
    let gh = INS_GRAPH_H;
    let ticks = env_graph_ticks(ins);
    f.fill(gx, gy, gw, gh, SCOPE_BG);
    f.rect(gx, gy, gw, gh, PANEL_LINE);
    // Grid.
    for k in 0..=4 {
        let tx = ticks * k / 4;
        let (px, _) = env_point_px(ticks, gx, gy, gw, gh, tx, 0);
        f.vline(
            px,
            gy + 2,
            gh - 4,
            if k == 0 || k == 4 { 0x223050 } else { 0x18263C },
        );
        let vy = 64 * k / 4;
        let (_, py) = env_point_px(ticks, gx, gy, gw, gh, 0, vy);
        f.hline(
            gx + 2,
            py,
            gw - 4,
            if k == 2 {
                0x2A3A58
            } else if k == 0 || k == 4 {
                0x223050
            } else {
                0x18263C
            },
        );
    }
    match app.env_edit {
        EnvKind::Vol => {
            draw_env_curve(
                f,
                gx,
                gy,
                gw,
                gh,
                ticks,
                &ins.pan_env,
                EnvKind::Pan,
                false,
                None,
            );
            draw_env_curve(
                f,
                gx,
                gy,
                gw,
                gh,
                ticks,
                &ins.vol_env,
                EnvKind::Vol,
                true,
                app.env_point_sel,
            );
        }
        EnvKind::Pan => {
            draw_env_curve(
                f,
                gx,
                gy,
                gw,
                gh,
                ticks,
                &ins.vol_env,
                EnvKind::Vol,
                false,
                None,
            );
            draw_env_curve(
                f,
                gx,
                gy,
                gw,
                gh,
                ticks,
                &ins.pan_env,
                EnvKind::Pan,
                true,
                app.env_point_sel,
            );
        }
    }
    // Axis legend / empty hint.
    if app.active_env(ins).points.is_empty() {
        f.text_center(
            gx + gw / 2,
            gy + gh / 2 - 4,
            "Click to add envelope points",
            0x557799,
        );
    }
    f.text(gx + 4, gy + gh - 10, &format!("T 0..{}", ticks), 0x446688);
    f.text(gx + gw - 84, gy + 2, "V 0..64", 0x446688);

    // Envelope parameter fields.
    let fy = INS_FIELDS_Y;
    let (sus_f, lps_f, lpe_f) = match app.env_edit {
        EnvKind::Vol => (
            NumField::VolSustain,
            NumField::VolLoopStart,
            NumField::VolLoopEnd,
        ),
        EnvKind::Pan => (
            NumField::PanSustain,
            NumField::PanLoopStart,
            NumField::PanLoopEnd,
        ),
    };
    draw_edit_field(f, spots, app, eng, 8, fy + 2, "SUS", 36, fy, 20, sus_f, 2);
    draw_edit_field(f, spots, app, eng, 66, fy + 2, "LPS", 94, fy, 20, lps_f, 2);
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        124,
        fy + 2,
        "LPE",
        152,
        fy,
        20,
        lpe_f,
        2,
    );
    f.text(184, fy + 2, &format!("PTS {:02}", env_pts_len), DGRAY);
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        236,
        fy + 2,
        "FADE",
        268,
        fy,
        28,
        NumField::Fadeout,
        3,
    );

    // Vibrato row.
    let vy = INS_VIB_Y;
    f.text(8, vy + 2, "VIB", DGRAY);
    let vtype = ["SINE", "SQR", "RAMP+", "RAMP-"][(ins.vibrato.kind & 3) as usize];
    f.button(36, vy, 56, 12, vtype, LGRAY, 0x000066, false);
    spot(spots, 36, vy, 56, 12, Action::VibTypeCycle);
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        100,
        vy + 2,
        "SWP",
        128,
        vy,
        20,
        NumField::VibSweep,
        2,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        154,
        vy + 2,
        "DEP",
        182,
        vy,
        20,
        NumField::VibDepth,
        2,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        208,
        vy + 2,
        "RATE",
        240,
        vy,
        20,
        NumField::VibRate,
        2,
    );

    // Sample map.
    f.text(8, 305, "SAMPLE MAP", LBLUE);
    f.text(92, 305, "click=cyc drag=paint", DGRAY);
    f.button(256, 302, 60, 12, "MAP ALL", LGRAY, 0x000066, false);
    spot(spots, 256, 302, 60, 12, Action::SampleMapAll);
    for row in 0..INS_MAP_ROWS {
        for col in 0..INS_MAP_COLS {
            let note_idx = (row * 12 + col) as usize;
            if note_idx >= 96 {
                continue;
            }
            let cx = INS_MAP_X + col * INS_MAP_CW;
            let cy = INS_MAP_Y + row * INS_MAP_CH;
            let map = ins.sample_map[note_idx];
            let exists = (map as usize) < ins.samples.len();
            let selected = exists && map as usize == app.selected_sample;
            let (bg, border) = if selected {
                (0x00142E, 0x3A6FA8)
            } else if exists {
                (0x060E1C, 0x25507A)
            } else {
                (0x080810, 0x1B1E2C)
            };
            let cell_w = INS_MAP_CW - 2;
            f.fill(cx, cy, cell_w, INS_MAP_CH, bg);
            f.rect(cx, cy, cell_w, INS_MAP_CH, border);
            let txt = if ins.samples.is_empty() {
                "..".to_string()
            } else {
                hex(map as u32, 2)
            };
            let colr = if selected {
                YELLOW
            } else if exists {
                LGRAY
            } else {
                DGRAY
            };
            f.text(cx + 1, cy, &txt, colr);
        }
    }

    // Right panel.
    let rpw = MAIN_W - 322 - 4;
    f.fill(322, 145, rpw, 241, PANEL_BG);
    f.rect(322, 145, rpw, 241, PANEL_LINE);
    f.text(
        328,
        150,
        &format!("SAMPLES ({}/16)", ins.samples.len()),
        LBLUE,
    );
    let starter_x = MAIN_W - 8 - 112;
    let sound_lab_x = starter_x - 6 - 76;
    f.button(
        sound_lab_x,
        146,
        76,
        14,
        "Sound Lab",
        LGRAY,
        0x000066,
        false,
    );
    spot(spots, sound_lab_x, 146, 76, 14, Action::OpenSoundLab);
    f.button(
        starter_x,
        146,
        112,
        14,
        "Starter Kit",
        LGRAY,
        0x000066,
        false,
    );
    spot(spots, starter_x, 146, 112, 14, Action::LoadStarterKit);

    if ins.samples.is_empty() {
        f.text(328, 168, "No samples in this instrument yet.", DGRAY);
        f.text(328, 180, "Use Import to load a WAV file,", DGRAY);
        f.text(328, 192, "or New to add a blank sample.", DGRAY);
    } else {
        for i in 0..ins.samples.len().min(MAX_SAMPLES_PER_INSTRUMENT) {
            let col = i / INS_LIST_ROWS;
            let row = i % INS_LIST_ROWS;
            let x = 326 + col as i32 * INS_LIST_COL_W;
            let y = INS_LIST_Y + row as i32 * INS_LIST_ROW_H;
            let s = &ins.samples[i];
            let selected = i == app.selected_sample;
            let bg = if selected { CURSOR_BG } else { DIM_BG };
            let cell_w = INS_LIST_COL_W - 6;
            f.fill(x, y, cell_w, 12, bg);
            f.rect(
                x,
                y,
                cell_w,
                12,
                if selected { YELLOW } else { PANEL_LINE_DIM },
            );
            let nm = if s.name.is_empty() {
                "(unnamed)"
            } else {
                s.name.as_str()
            };
            f.text(
                x + 3,
                y + 2,
                &format!("{:02X}", i),
                if selected { YELLOW } else { LBLUE },
            );
            f.text_lim(x + 24, y + 2, nm, if selected { YELLOW } else { WHITE }, 11);
            f.text_lim(x + 118, y + 2, &format!("{}", s.data.len()), LGRAY, 6);
            spot(spots, x, y, 148, 12, Action::SampleSelect(i));
        }
    }
    // Buttons under sample list.
    let btn_y = 278;
    f.button(326, btn_y, 88, 14, "Import WAV", LGRAY, 0x000066, false);
    spot(spots, 326, btn_y, 88, 14, Action::SampleImport);
    f.button(418, btn_y, 56, 14, "New", LGRAY, 0x000066, false);
    spot(spots, 418, btn_y, 56, 14, Action::SampleNew);
    f.button(478, btn_y, 56, 14, "Delete", LGRAY, 0x000066, false);
    spot(spots, 478, btn_y, 56, 14, Action::SampleDelete);
    f.button(538, btn_y, 72, 14, "Name", LGRAY, 0x000066, false);
    spot(spots, 538, btn_y, 72, 14, Action::RenameSample);

    // Current sample properties.
    let smp = ins.samples.get(app.selected_sample);
    let ny = 300;
    let nm = smp
        .map(|s| s.name.as_str())
        .unwrap_or("(no sample selected)");
    f.text(328, ny, "NAME", DGRAY);
    f.text_lim(
        372,
        ny,
        if nm.is_empty() { "(unnamed)" } else { nm },
        if smp.is_some() { LCYAN } else { DGRAY },
        22,
    );
    spot(spots, 328, ny - 2, 280, 12, Action::RenameSample);

    draw_edit_field(
        f,
        spots,
        app,
        eng,
        326,
        316,
        "VOL",
        352,
        314,
        28,
        NumField::SmpVolume,
        2,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        386,
        316,
        "FIN",
        412,
        314,
        20,
        NumField::SmpFinetune,
        2,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        440,
        316,
        "PAN",
        466,
        314,
        32,
        NumField::SmpPanning,
        3,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        506,
        316,
        "REL",
        532,
        314,
        40,
        NumField::SmpRelNote,
        4,
    );

    let loop_label = smp.map(|s| s.loop_type.label()).unwrap_or("OFF");
    f.text(326, 334, "LOOP", DGRAY);
    f.button(
        364,
        330,
        44,
        14,
        loop_label,
        LGRAY,
        0x000066,
        smp.map(|s| s.loop_type != LoopType::None).unwrap_or(false),
    );
    spot(spots, 364, 330, 44, 14, Action::SampleLoopCycle);
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        414,
        334,
        "START",
        458,
        332,
        48,
        NumField::SmpLoopStart,
        6,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        512,
        334,
        "LEN",
        544,
        332,
        48,
        NumField::SmpLoopLength,
        6,
    );

    let bits = smp.map(|s| s.bits).unwrap_or(16);
    f.text(326, 352, "BITS", DGRAY);
    f.button(
        364,
        348,
        44,
        14,
        &format!("{}", bits),
        LGRAY,
        0x000066,
        false,
    );
    spot(spots, 364, 348, 44, 14, Action::SampleBitsCycle);
    if let Some(s) = smp {
        f.text(418, 352, &format!("FRAMES {}", s.data.len()), LGRAY);
    }
    // Instrument/sample workflow actions.
    let wy = 365;
    f.button(326, wy, 60, 14, "New Ins", LGRAY, 0x000066, false);
    spot(spots, 326, wy, 60, 14, Action::NewInstrument);
    f.button(390, wy, 60, 14, "Dup Ins", LGRAY, 0x000066, false);
    spot(spots, 390, wy, 60, 14, Action::DuplicateInstrument);
    f.button(454, wy, 60, 14, "Dup Smp", LGRAY, 0x000066, false);
    spot(spots, 454, wy, 60, 14, Action::SampleDuplicate);
    f.button(518, wy, 86, 14, "To New Ins", LGRAY, 0x000066, false);
    spot(spots, 518, wy, 86, 14, Action::MoveSampleNewInstrument);
}

// ---------------------------------------------------------------------------
// Sample editor
// ---------------------------------------------------------------------------

fn draw_sample(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    let ins_num = app.current_instrument_number();
    let ins = &module.instruments[(ins_num - 1) as usize];
    let n_samples = ins.samples.len();
    let smp = ins.samples.get(app.selected_sample);

    // Header row.
    f.text(8, 148, "SAMPLE EDITOR", YELLOW);
    f.text_lim(
        136,
        148,
        &format!(
            "INS {:02X}/80  SMP {}/{}",
            ins_num,
            if n_samples == 0 {
                0
            } else {
                app.selected_sample + 1
            },
            n_samples
        ),
        LBLUE,
        32,
    );
    let starter_x = MAIN_W - 8 - 112;
    let sound_lab_x = starter_x - 6 - 76;
    f.button(
        sound_lab_x,
        145,
        76,
        14,
        "Sound Lab",
        LGRAY,
        0x000066,
        false,
    );
    spot(spots, sound_lab_x, 145, 76, 14, Action::OpenSoundLab);
    f.button(
        starter_x,
        145,
        112,
        14,
        "Starter Kit",
        LGRAY,
        0x000066,
        false,
    );
    spot(spots, starter_x, 145, 112, 14, Action::LoadStarterKit);
    let name = smp
        .map(|s| s.name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("(no sample)");
    f.button(
        8,
        160,
        160,
        14,
        &format!("Name: {}", take_chars(name, 13)),
        LGRAY,
        0x000066,
        false,
    );
    spot(spots, 8, 160, 160, 14, Action::RenameSample);
    f.button(170, 160, 20, 14, "<", LGRAY, 0x000066, false);
    spot(spots, 170, 160, 20, 14, Action::SamplePrev);
    f.button(192, 160, 20, 14, ">", LGRAY, 0x000066, false);
    spot(spots, 192, 160, 20, 14, Action::SampleNext);
    f.button(218, 160, 84, 14, "Import WAV", LGRAY, 0x000066, false);
    spot(spots, 218, 160, 84, 14, Action::SampleImport);
    f.button(304, 160, 52, 14, "New", LGRAY, 0x000066, false);
    spot(spots, 304, 160, 52, 14, Action::SampleNew);
    f.button(358, 160, 62, 14, "Delete", LGRAY, 0x000066, false);
    spot(spots, 358, 160, 62, 14, Action::SampleDelete);
    if let Some(s) = smp {
        let end = s.loop_start.saturating_add(s.loop_length);
        let info = if s.loop_type == LoopType::None {
            format!("LEN {}  LOOP OFF", s.data.len())
        } else {
            format!(
                "LEN {}  LOOP {} {}+{}",
                s.data.len(),
                s.loop_type.label(),
                s.loop_start,
                end
            )
        };
        f.text_lim(428, 163, &info, LGRAY, 26);
    } else {
        f.text(428, 163, "No sample selected", DGRAY);
    }

    // Waveform panel.
    let wx = WAVE_X;
    let wy = WAVE_Y;
    let ww = WAVE_W;
    let wh = WAVE_H;
    f.fill(wx, wy, ww, wh, SCOPE_BG);
    f.rect(wx, wy, ww, wh, PANEL_LINE);

    let loop_lane_y = wy;
    let sel_lane_y = wy + WAVE_LOOP_LANE_H;
    let body_y = WAVE_BODY_Y;
    let body_h = WAVE_BODY_H;

    // Lanes backgrounds.
    f.fill(
        wx + 1,
        loop_lane_y + 1,
        ww - 2,
        WAVE_LOOP_LANE_H - 2,
        0x060E22,
    );
    f.fill(
        wx + 1,
        sel_lane_y + 1,
        ww - 2,
        WAVE_SEL_LANE_H - 2,
        0x070A10,
    );
    f.fill(wx + 1, body_y, ww - 2, body_h - 1, 0x000810);
    f.hline(wx + 1, body_y + body_h / 2, ww - 2, 0x162840);
    for k in 1..8 {
        f.vline(wx + k * ww / 8, body_y, body_h - 1, 0x0E1A2A);
    }

    if let Some(s) = smp {
        let len = s.data.len();
        if len > 0 {
            let sel = app.wave_sel.filter(|(a, b)| *b <= len && b > a);
            // Loop lane.
            if s.has_valid_loop() {
                let x0 = sample_to_px(s.loop_start as usize, len, wx, ww);
                let x1 = sample_to_px(s.loop_end(), len, wx, ww);
                f.fill(
                    x0,
                    loop_lane_y + 1,
                    (x1 - x0).max(1),
                    WAVE_LOOP_LANE_H - 2,
                    0x0B3A66,
                );
                f.vline(x0, loop_lane_y + 1, WAVE_LOOP_LANE_H - 2, LCYAN);
                f.vline(x1, loop_lane_y + 1, WAVE_LOOP_LANE_H - 2, LCYAN);
                f.fill(x0, loop_lane_y + 2, 4, 4, LCYAN);
                f.fill(x1 - 3, loop_lane_y + 2, 4, 4, LCYAN);
                if x1 - x0 > 72 {
                    let label = format!(
                        "LOOP {} {}+{}",
                        s.loop_type.label(),
                        s.loop_start,
                        s.loop_length
                    );
                    f.text(x0 + 6, loop_lane_y + 4, &label, WHITE);
                }
            } else {
                f.text(
                    wx + 5,
                    loop_lane_y + 4,
                    "LOOP LANE  (drag to set loop)",
                    0x446688,
                );
            }
            // Selection lane.
            if let Some((a, b)) = sel {
                let x0 = sample_to_px(a, len, wx, ww);
                let x1 = sample_to_px(b, len, wx, ww);
                f.fill(
                    x0,
                    sel_lane_y + 1,
                    (x1 - x0).max(1),
                    WAVE_SEL_LANE_H - 2,
                    0x0C3A22,
                );
                f.vline(x0, sel_lane_y + 1, WAVE_SEL_LANE_H - 2, LGREEN);
                f.vline(x1, sel_lane_y + 1, WAVE_SEL_LANE_H - 2, LGREEN);
                let label = format!("SEL {}..{} ({} fr)", a, b, b - a);
                if x1 - x0 > label.chars().count() as i32 * 8 + 8 {
                    f.text(x0 + 4, sel_lane_y + 2, &label, LGREEN);
                } else {
                    f.text(wx + 5, sel_lane_y + 2, &label, LGREEN);
                }
            } else {
                f.text(
                    wx + 5,
                    sel_lane_y + 2,
                    "SELECTION  (drag in waveform)",
                    0x446688,
                );
            }
            // Waveform body.
            draw_waveform_view(
                f,
                wx + 1,
                body_y,
                ww - 2,
                body_h - 1,
                &s.data,
                sel,
                LCYAN,
                true,
            );
            // Selection boundary lines in the body.
            if let Some((a, b)) = sel {
                let x0 = sample_to_px(a, len, wx, ww);
                let x1 = sample_to_px(b, len, wx, ww);
                f.vline(x0, body_y, body_h - 1, LGREEN);
                f.vline(x1, body_y, body_h - 1, LGREEN);
            }
            // Loop boundary lines in body when loop active.
            if s.has_valid_loop() {
                let x0 = sample_to_px(s.loop_start as usize, len, wx, ww);
                let x1 = sample_to_px(s.loop_end(), len, wx, ww);
                for yy in (body_y..body_y + body_h - 1).step_by(4) {
                    f.pixel(x0, yy, LCYAN);
                    f.pixel(x1, yy, LCYAN);
                }
            }
            // Live playhead while this sample is previewing (piano keys/Space/PLAY).
            if let Some(pos) = eng.preview_sample_pos(ins_num, app.selected_sample) {
                let px = sample_to_px(pos.round() as usize, len, wx + 1, ww - 2);
                f.vline(px, body_y, body_h - 1, YELLOW);
                f.fill(px - 1, body_y, 3, 2, WHITE);
            }
        } else {
            f.text_center(wx + ww / 2, wy + wh / 2, "SAMPLE IS EMPTY", DGRAY);
        }
    } else {
        f.text_center(wx + ww / 2, wy + wh / 2 - 8, "NO SAMPLE SELECTED", DGRAY);
        f.text_center(
            wx + ww / 2,
            wy + wh / 2 + 6,
            "Import a WAV or add a blank sample",
            0x446688,
        );
    }

    // Operation buttons row A.
    let by = 294;
    let buttons: [(&str, i32, i32, Action); 10] = [
        ("Norm", 8, 48, Action::SampleNormalize),
        ("Reverse", 60, 68, Action::SampleReverse),
        ("Crop", 132, 44, Action::SampleCrop),
        ("Silence", 180, 64, Action::SampleSilence),
        ("FadeIn", 248, 56, Action::SampleFadeIn),
        ("FadeOut", 308, 64, Action::SampleFadeOut),
        ("Amp+", 376, 48, Action::SampleAmpUp),
        ("Amp-", 428, 48, Action::SampleAmpDown),
        ("LoopSel", 480, 64, Action::SampleLoopSel),
        ("LoopOff", 548, 64, Action::SampleLoopOff),
    ];
    for (label, x, w, action) in buttons {
        f.button(x, by, w, 14, label, LGRAY, 0x000066, false);
        spot(spots, x, by, w, 14, action);
    }

    // Row B: loop / bits / clear selection.
    let by2 = 312;
    let loop_txt = smp.map(|s| s.loop_type.label()).unwrap_or("OFF");
    f.button(
        8,
        by2,
        96,
        14,
        &format!("Loop: {}", loop_txt),
        LGRAY,
        0x000066,
        smp.map(|s| s.loop_type != LoopType::None).unwrap_or(false),
    );
    spot(spots, 8, by2, 96, 14, Action::SampleLoopCycle);
    let bits = smp.map(|s| s.bits).unwrap_or(16);
    f.button(
        108,
        by2,
        72,
        14,
        &format!("Bits: {}", bits),
        LGRAY,
        0x000066,
        false,
    );
    spot(spots, 108, by2, 72, 14, Action::SampleBitsCycle);
    f.button(184, by2, 64, 14, "ClrSel", LGRAY, 0x000066, false);
    spot(spots, 184, by2, 64, 14, Action::SampleClearSel);
    if let Some(s) = smp {
        f.text(
            260,
            by2 + 3,
            &format!(
                "{} frames  {} bit  peak {:.2}",
                s.data.len(),
                s.bits,
                s.data.iter().fold(0.0f32, |a, b| a.max(b.abs()))
            ),
            LGRAY,
        );
    }

    // Row C/D: sample parameter fields.
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        8,
        334,
        "VOL",
        36,
        332,
        40,
        NumField::SmpVolume,
        2,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        88,
        334,
        "FIN",
        116,
        332,
        28,
        NumField::SmpFinetune,
        2,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        154,
        334,
        "PAN",
        182,
        332,
        40,
        NumField::SmpPanning,
        3,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        232,
        334,
        "REL",
        260,
        332,
        44,
        NumField::SmpRelNote,
        4,
    );
    if let Some(s) = smp {
        let end = s.loop_start.saturating_add(s.loop_length);
        f.text(318, 334, &format!("LOOP END {}", end), DGRAY);
    }
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        8,
        352,
        "LOOP START",
        92,
        350,
        64,
        NumField::SmpLoopStart,
        6,
    );
    draw_edit_field(
        f,
        spots,
        app,
        eng,
        168,
        352,
        "LOOP LENGTH",
        260,
        350,
        64,
        NumField::SmpLoopLength,
        6,
    );

    f.text(
        8,
        366,
        "Drag in waveform to select; drag the top lane to set a loop.",
        0x557799,
    );
    f.text(
        8,
        375,
        "LoopSel uses the selection. Delete clears the selection.",
        0x557799,
    );
}

// ---------------------------------------------------------------------------
// Orders / song settings
// ---------------------------------------------------------------------------

fn draw_orders(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    let total = module.orders.len();
    // Left list panel.
    f.fill(4, 145, 244, 378, PANEL_BG);
    f.rect(4, 145, 244, 378, PANEL_LINE);
    f.text(10, 148, &format!("ORDER LIST ({:02X})", total), LBLUE);
    let visible = ORDERS_VISIBLE;
    let mut scroll = app.order_scroll.min(total.saturating_sub(visible));
    let ensure = |s: &mut usize, idx: usize| {
        if idx < *s {
            *s = idx;
        } else if idx >= *s + visible {
            *s = idx + 1 - visible;
        }
    };
    ensure(&mut scroll, app.selected_order.min(total.saturating_sub(1)));
    let playing_order = if eng.playing && matches!(eng.mode, PlayMode::Song | PlayMode::Jam) {
        Some(eng.song_pos)
    } else {
        None
    };
    if let Some(po) = playing_order {
        if app.follow_playback {
            ensure(&mut scroll, po);
        }
    }
    for i in 0..visible {
        let oi = scroll + i;
        if oi >= total {
            break;
        }
        let ry = ORDERS_LIST_Y + i as i32 * ORDERS_ROW_H;
        let sel = oi == app.selected_order;
        let play = playing_order == Some(oi);
        let bg = if play {
            PLAY_BG
        } else if sel {
            CURSOR_BG
        } else if i % 2 == 0 {
            0x000C1C
        } else {
            PANEL_BG
        };
        let row_w = (ORDERS_SCROLL_X - 8 - 2).max(40);
        f.fill(8, ry, row_w, ORDERS_ROW_H, bg);
        if play {
            f.fill(8, ry, 2, ORDERS_ROW_H, LRED);
        }
        let pat_idx = module.orders[oi] as usize;
        let (rows, events) = module
            .pattern_at(pat_idx)
            .map(|p| (p.rows, p.cells.iter().filter(|c| !c.is_empty()).count()))
            .unwrap_or((0, 0));
        let marker = if play {
            ">"
        } else if sel {
            "*"
        } else {
            " "
        };
        let txt = format!(
            "{} {:02X} PAT {:02X} {:3}r {:4}ev",
            marker, oi, pat_idx, rows, events
        );
        f.text_lim(
            11,
            ry + 2,
            &txt,
            if play || sel { YELLOW } else { LGRAY },
            ((row_w - 6) / 8) as usize,
        );
        spot(spots, 8, ry, row_w, ORDERS_ROW_H, Action::OrderSelect(oi));
    }
    f.scrollbar_v(
        ORDERS_SCROLL_X,
        ORDERS_SCROLL_Y,
        ORDERS_SCROLL_W,
        ORDERS_SCROLL_H,
        total,
        visible,
        scroll,
    );

    // Right settings panel.
    let rpw = MAIN_W - 250 - 4;
    f.fill(250, 145, rpw, 378, PANEL_BG);
    f.rect(250, 145, rpw, 378, PANEL_LINE);
    f.text(258, 150, "SONG SETTINGS", YELLOW);

    let mname = if module.name.is_empty() {
        "(untitled)"
    } else {
        &module.name
    };
    f.text(258, 170, "Name", DGRAY);
    f.text_lim(306, 170, mname, LCYAN, 24);
    f.button(500, 166, 116, 14, "Rename Module", LGRAY, 0x000066, false);
    spot(spots, 500, 166, 116, 14, Action::RenameModule);

    // Helper for a labeled value with -/+ buttons.
    let draw_stepper = |f: &mut Frame,
                        spots: &mut Vec<Hotspot>,
                        y: i32,
                        label: &str,
                        value: String,
                        dec: Action,
                        inc: Action| {
        f.text(258, y + 2, label, LGRAY);
        f.button(360, y, 20, 14, "-", WHITE, 0x000066, false);
        spot(spots, 360, y, 20, 14, dec);
        f.fill(384, y, 52, 14, BLACK);
        f.rect(384, y, 52, 14, PANEL_LINE_DIM);
        f.text(392, y + 2, &value, YELLOW);
        f.button(440, y, 20, 14, "+", WHITE, 0x000066, false);
        spot(spots, 440, y, 20, 14, inc);
    };

    draw_stepper(
        f,
        spots,
        190,
        "Channels",
        format!("{}", module.channels),
        Action::ChanDec,
        Action::ChanInc,
    );
    draw_stepper(
        f,
        spots,
        208,
        "Speed",
        format!("{}", module.speed),
        Action::SpeedDec,
        Action::SpeedInc,
    );
    draw_stepper(
        f,
        spots,
        226,
        "BPM",
        format!("{}", module.bpm),
        Action::BpmDec,
        Action::BpmInc,
    );
    draw_stepper(
        f,
        spots,
        244,
        "Restart order",
        format!("{:02X}", module.restart_pos),
        Action::RestartDec,
        Action::RestartInc,
    );

    f.text(258, 266, "Engine", LGRAY);
    f.button(
        368,
        262,
        112,
        14,
        if module.linear() {
            "XM LINEAR"
        } else {
            "PT AMIGA"
        },
        LGRAY,
        0x000066,
        true,
    );
    spot(spots, 368, 262, 112, 14, Action::ToggleLinear);
    f.text(494, 265, "click to switch", DGRAY);

    // Order actions.
    let ay = 286;
    f.button(258, ay, 42, 16, "+Ord", LGRAY, 0x000066, false);
    spot(spots, 258, ay, 42, 16, Action::OrderAdd);
    f.button(304, ay, 42, 16, "-Ord", LGRAY, 0x000066, false);
    spot(spots, 304, ay, 42, 16, Action::OrderRemove);
    f.button(350, ay, 34, 16, "Up", LGRAY, 0x000066, false);
    spot(spots, 350, ay, 34, 16, Action::OrderMoveUp);
    f.button(388, ay, 42, 16, "Down", LGRAY, 0x000066, false);
    spot(spots, 388, ay, 42, 16, Action::OrderMoveDown);
    f.button(434, ay, 42, 16, "New", LGRAY, 0x000066, false);
    spot(spots, 434, ay, 42, 16, Action::NewPattern);
    f.button(480, ay, 66, 16, "Exp MOD", LGRAY, 0x000066, false);
    spot(spots, 480, ay, 66, 16, Action::ExportMod);
    f.button(550, ay, 66, 16, "Exp WAV", LGRAY, 0x000066, false);
    spot(spots, 550, ay, 66, 16, Action::ExportWav);

    let cur_order = app.selected_order.min(total.saturating_sub(1));
    let cur_pat = module.orders.get(cur_order).copied().unwrap_or(0) as usize;
    let cur_rows = module.pattern_at(cur_pat).map(|p| p.rows).unwrap_or(0);
    draw_stepper(
        f,
        spots,
        310,
        "Order pattern",
        format!("{:02X}", cur_pat),
        Action::OrderPatternDec,
        Action::OrderPatternInc,
    );
    draw_stepper(
        f,
        spots,
        328,
        "Pattern rows",
        format!("{}", cur_rows),
        Action::RowsDec,
        Action::RowsInc,
    );
    f.text(494, 313, "step = 4 rows", DGRAY);
    f.text(494, 331, "selected order", DGRAY);

    // Transport buttons.
    let ty = 350;
    f.button(
        258,
        ty,
        104,
        16,
        "Play Song F5",
        LGRAY,
        0x000066,
        eng.playing && eng.mode == PlayMode::Song,
    );
    spot(spots, 258, ty, 104, 16, Action::PlaySong);
    f.button(
        366,
        ty,
        124,
        16,
        "Play Pattern F6",
        LGRAY,
        0x000066,
        eng.playing && eng.mode == PlayMode::Pattern,
    );
    spot(spots, 366, ty, 124, 16, Action::PlayPattern);
    f.button(494, ty, 124, 16, "From Cursor F7", LGRAY, 0x000066, false);
    spot(spots, 494, ty, 124, 16, Action::PlayFromCursor);

    f.text_lim(
        258,
        372,
        &format!(
            "Selected order {:02X} -> pattern {:02X}, {} rows",
            cur_order, cur_pat, cur_rows
        ),
        0x557799,
        44,
    );

    f.hline(258, 388, MAIN_W - 4 - 258 - 8, PANEL_LINE_DIM);
    f.text(258, 396, "ENGINE & EXPORT NOTES", YELLOW);
    let notes = [
        "Engine: XM linear or ProTracker Amiga periods.",
        "MOD export: 4 channels, 31 samples, 64 rows.",
        "Samples convert to 8-bit; bad FX are warned.",
        "Over-limit orders/patterns are clamped.",
        "Deck ORDER list jumps fast; wheel scrolls.",
    ];
    for (i, line) in notes.iter().enumerate() {
        f.text_lim(258, 412 + i as i32 * 12, line, 0x6688AA, 46);
    }
}

fn pattern_color(idx: usize) -> u32 {
    const PALETTE: [u32; 8] = [
        LCYAN, LGREEN, LBLUE, YELLOW, LMAGENTA, WHITE, 0x66CCFF, 0xCCAA66,
    ];
    PALETTE[idx % PALETTE.len()]
}

// ---------------------------------------------------------------------------
// Song Arranger (per-channel pattern lane matrix)
// ---------------------------------------------------------------------------

fn draw_arranger(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    let orders = module.orders.len();
    let channels = module.channels.max(1);
    let slot = app.selected_order.min(orders.saturating_sub(1));
    let primary = module.pattern_for_order(slot);
    let overrides = module.arranger_override_count();

    // Header / action bar.
    f.fill(
        0,
        ARR_HEADER_Y,
        MAIN_W,
        ARR_COLHEAD_Y - ARR_HEADER_Y,
        0x00002A,
    );
    f.hline(0, ARR_COLHEAD_Y - 1, MAIN_W, PANEL_LINE);
    f.text(6, ARR_HEADER_Y + 2, "ARRANGER", YELLOW);
    f.text_lim(
        78,
        ARR_HEADER_Y + 2,
        &format!(
            "SLOT {:02X}/{:02X} P{:02X} O{:02X}",
            slot,
            orders.max(1),
            primary,
            overrides
        ),
        LBLUE,
        19,
    );
    let by = ARR_HEADER_Y + 1;
    let bh = 12;
    let buttons: [(&str, i32, i32, Action); 7] = [
        ("+Slot", 240, 44, Action::OrderAdd),
        ("-Slot", 288, 44, Action::OrderRemove),
        ("Up", 336, 30, Action::OrderMoveUp),
        ("Down", 370, 40, Action::OrderMoveDown),
        ("Pick", 414, 36, Action::ArrangerPickLane),
        ("To Pat", 454, 52, Action::ArrangerMaterializeSlot),
        ("Save Proj", 510, 76, Action::SaveProject),
    ];
    for (label, bx, bw, action) in buttons {
        f.button(bx, by, bw, bh, label, LGRAY, 0x000066, false);
        spot(spots, bx, by, bw, bh, action);
    }

    // Channel column header.
    f.fill(
        0,
        ARR_COLHEAD_Y,
        MAIN_W,
        ARR_ROWS_Y - ARR_COLHEAD_Y,
        0x000018,
    );
    f.hline(0, ARR_ROWS_Y - 1, MAIN_W, PANEL_LINE_DIM);
    f.text(4, ARR_COLHEAD_Y + 1, "SLOT", LBLUE);
    for col in 0..ARR_VIEW_CHANNELS {
        let ch = app.scroll_channel + col;
        if ch >= channels {
            break;
        }
        let x = ARR_GUTTER + col as i32 * ARR_CELL_W;
        f.text(
            x + 4,
            ARR_COLHEAD_Y + 1,
            &format!("CH{:02}", ch + 1),
            if ch == app.cursor_channel {
                YELLOW
            } else {
                LBLUE
            },
        );
    }

    let scroll = visible_scroll_offset(app.arr_scroll, slot, orders.max(1), ARR_VISIBLE);
    let playing_order = if eng.playing && matches!(eng.mode, PlayMode::Song | PlayMode::Jam) {
        Some(eng.song_pos)
    } else {
        None
    };
    for vis in 0..ARR_VISIBLE {
        let s_idx = scroll + vis;
        if s_idx >= orders {
            break;
        }
        let y = ARR_ROWS_Y + vis as i32 * ARR_ROW_H;
        let selected_slot = s_idx == app.selected_order;
        let play = playing_order == Some(s_idx);
        let row_bg = if play {
            PLAY_BG
        } else if selected_slot {
            0x001030
        } else if vis % 2 == 0 {
            0x000C1C
        } else {
            0x000008
        };
        f.fill(0, y, MAIN_W, ARR_ROW_H, row_bg);
        if play {
            f.fill(0, y, 2, ARR_ROW_H, LRED);
        }
        f.text(
            8,
            y + 6,
            &format!("{:02X}", s_idx),
            if play || selected_slot { YELLOW } else { LGRAY },
        );

        for col in 0..ARR_VIEW_CHANNELS {
            let ch = app.scroll_channel + col;
            if ch >= channels {
                break;
            }
            let x = ARR_GUTTER + col as i32 * ARR_CELL_W;
            let cw = ARR_CELL_W - 3;
            let ch_h = ARR_ROW_H - 2;
            let cx = x + 1;
            let cy = y + 1;
            let lane = module.lane_ref(s_idx, ch);
            let selected_cell = selected_slot && ch == app.cursor_channel;
            let (label, fg, bg, border) = match lane {
                LaneRef::Primary => {
                    let pat = module.pattern_for_order(s_idx);
                    (
                        format!("P{:02X}", pat),
                        pattern_color(pat),
                        if selected_cell { CURSOR_BG } else { 0x060E1C },
                        if selected_cell {
                            YELLOW
                        } else {
                            PANEL_LINE_DIM
                        },
                    )
                }
                LaneRef::Pattern(p) => {
                    let pc = pattern_color(p as usize);
                    (
                        format!("*P{:02X}", p),
                        if selected_cell { YELLOW } else { pc },
                        if selected_cell { CURSOR_BG } else { 0x14263F },
                        if selected_cell { YELLOW } else { pc },
                    )
                }
                LaneRef::Off => (
                    "OFF".to_string(),
                    if selected_cell { YELLOW } else { RED },
                    if selected_cell { CURSOR_BG } else { 0x0A0808 },
                    if selected_cell {
                        YELLOW
                    } else {
                        PANEL_LINE_DIM
                    },
                ),
            };
            f.fill(cx, cy, cw, ch_h, bg);
            f.rect(cx, cy, cw, ch_h, border);
            f.text_lim(cx + 6, cy + 5, &label, fg, 9);
        }
    }

    draw_pattern_channel_bar(f, app, module);
}

// ---------------------------------------------------------------------------
// Live Jam clip launcher
// ---------------------------------------------------------------------------

fn draw_jam(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    let total = module.orders.len();
    let pages = app.jam_page_count(total.max(1));
    let page = app.jam_page.min(pages - 1);
    let playing_jam = eng.playing && eng.mode == PlayMode::Jam;
    let queued = if playing_jam {
        eng.queued_jam_order
    } else {
        None
    };

    f.text_lim(
        8,
        151,
        "LIVE JAM  click=queue  Shift+click=launch now",
        0x88AACC,
        78,
    );

    for idx in 0..JAM_PER_PAGE {
        let oi = page * JAM_PER_PAGE + idx;
        if oi >= total {
            break;
        }
        let col = idx % JAM_COLS;
        let row = idx / JAM_COLS;
        let x = JAM_GRID_X + col as i32 * (JAM_CELL_W + JAM_GAP_X);
        let y = JAM_GRID_Y + row as i32 * (JAM_CELL_H + JAM_GAP_Y);
        let pat_idx = module.pattern_for_order(oi);
        let rows = module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(0);
        let events = module.slot_event_count(oi);
        let is_playing = playing_jam && eng.song_pos == oi;
        let is_queued = queued == Some(oi);
        let is_selected = app.selected_order == oi;
        let bg = if is_playing {
            PLAY_BG
        } else if is_queued {
            0x243C00
        } else if is_selected {
            CURSOR_BG
        } else {
            DIM_BG
        };
        f.fill(x, y, JAM_CELL_W, JAM_CELL_H, bg);
        let border = if is_playing {
            LRED
        } else if is_queued {
            YELLOW
        } else if is_selected {
            WHITE
        } else {
            PANEL_LINE_DIM
        };
        f.rect(x, y, JAM_CELL_W, JAM_CELL_H, border);
        if is_playing {
            f.fill(x, y, 2, JAM_CELL_H, LRED);
        }
        let c1 = if is_playing {
            WHITE
        } else if is_queued || is_selected {
            YELLOW
        } else {
            LCYAN
        };
        f.text(x + 6, y + 4, &format!("{:02X}  P{:02X}", oi, pat_idx), c1);
        let (line2, c2) = if is_playing {
            ("PLAYING".to_string(), YELLOW)
        } else if is_queued {
            ("QUEUED (NEXT)".to_string(), YELLOW)
        } else {
            (format!("{}r {}ev", rows, events), LGRAY)
        };
        f.text_lim(x + 6, y + 15, &line2, c2, 14);
        spot(spots, x, y, JAM_CELL_W, JAM_CELL_H, Action::JamClip(oi));
    }

    f.text_lim(
        8,
        488,
        "Click: queue clip for next pattern boundary.  Shift+click: launch now.",
        0x6688AA,
        78,
    );
    f.text_lim(
        8,
        499,
        "Piano keys preview the selected instrument, snapped to scale when LOCK is on.",
        0x6688AA,
        78,
    );

    // ---- Right control panel --------------------------------------------
    let px = JAM_PANEL_X;
    let py = JAM_PANEL_Y;
    let pw = JAM_PANEL_W;
    let ph = JAM_PANEL_H;
    f.panel(px, py, pw, ph, "JAM", YELLOW);
    let ix = px + 6;
    let iw = pw - 12;

    let (state_txt, state_col) = if playing_jam {
        ("PLAY", YELLOW)
    } else if eng.playing {
        ("OTHER", LGRAY)
    } else {
        ("STOP", LGRAY)
    };
    draw_parts_owned(
        f,
        ix,
        py + 12,
        &[("STATE ".into(), DGRAY), (state_txt.into(), state_col)],
    );
    let focus = if playing_jam {
        eng.song_pos
    } else {
        app.selected_order
    };
    let focus = focus.min(total.saturating_sub(1));
    let focus_pat = module.pattern_for_order(focus);
    draw_parts_owned(
        f,
        ix,
        py + 23,
        &[
            ("CLIP ".into(), DGRAY),
            (format!("{:02X} P{:02X}", focus, focus_pat), LCYAN),
        ],
    );
    let next_txt = match queued {
        Some(o) => format!("{:02X}", o),
        None => "--".to_string(),
    };
    draw_parts_owned(
        f,
        ix,
        py + 34,
        &[
            ("NEXT ".into(), DGRAY),
            (next_txt, if queued.is_some() { YELLOW } else { DGRAY }),
        ],
    );

    f.button(ix, py + 48, 50, 16, "PLAY", WHITE, 0x000066, playing_jam);
    spot(spots, ix, py + 48, 50, 16, Action::JamPlaySelected);
    f.button(
        ix + 54,
        py + 48,
        iw - 54,
        16,
        "STOP",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, ix + 54, py + 48, iw - 54, 16, Action::Stop);

    f.text(ix, py + 72, &format!("PAGE {}/{}", page + 1, pages), DGRAY);
    f.button(ix, py + 82, 50, 16, "<<", WHITE, 0x000066, false);
    spot(spots, ix, py + 82, 50, 16, Action::JamPagePrev);
    f.button(ix + 54, py + 82, iw - 54, 16, ">>", WHITE, 0x000066, false);
    spot(spots, ix + 54, py + 82, iw - 54, 16, Action::JamPageNext);

    f.text(ix, py + 108, "SCALE LOCK", LBLUE);
    f.button(
        ix,
        py + 118,
        50,
        14,
        "LOCK",
        LGRAY,
        0x000066,
        app.jam_scale_lock,
    );
    spot(spots, ix, py + 118, 50, 14, Action::JamScaleLockToggle);
    let root_name = JAM_ROOT_NAMES[(app.jam_root % 12) as usize];
    f.button(
        ix + 54,
        py + 118,
        iw - 54,
        14,
        root_name,
        WHITE,
        0x000066,
        true,
    );
    spot(spots, ix + 54, py + 118, iw - 54, 14, Action::JamRootCycle);

    let scale_name = JAM_SCALES[app.jam_scale % JAM_SCALES.len()].0;
    f.button(ix, py + 138, iw, 14, scale_name, WHITE, 0x000066, true);
    spot(spots, ix, py + 138, iw, 14, Action::JamScaleCycle);

    let (note_txt, note_col) = match app.jam_last_note {
        Some(n) if n > 0 && n < NOTE_OFF => (note_to_string(n), YELLOW),
        _ => ("---".to_string(), DGRAY),
    };
    draw_parts_owned(
        f,
        ix,
        py + 162,
        &[("NOTE ".into(), DGRAY), (note_txt, note_col)],
    );
    f.text_lim(ix, py + 176, "Piano keys", 0x557799, 13);
    f.text_lim(ix, py + 186, "preview notes", 0x557799, 13);
    f.text_lim(ix, py + 196, "in this scale", 0x557799, 13);
    f.hline(ix, py + 210, iw, PANEL_LINE_DIM);
    let tips = [
        "Click=queue",
        "Shift=launch",
        "Enter=launch",
        "Space=play",
        "Wheel=page",
        "Up/Dn=clip",
    ];
    for (i, tip) in tips.iter().enumerate() {
        f.text_lim(ix, py + 219 + i as i32 * 10, tip, 0x446688, 13);
    }
}

/// Four-character whole-dB peak readout for the compact sidebar strip.
fn audio_db_short(db: f32) -> String {
    let s = if db <= -99.0 {
        "-inf".to_string()
    } else {
        format!("{db:.0}")
    };
    format!("{s:>4}")
}

/// Stable health colour for the pre-limiter peak readout: green while the
/// lookahead limiter protects the output, yellow when bypassed, red only when
/// actual hard clipping has been counted.
fn audio_peak_color(eng: &Engine, db: f32) -> u32 {
    if db <= -99.0 {
        DGRAY
    } else if eng.hard_clip_frames_display() > 0 {
        LRED
    } else if !eng.limiter_enabled() {
        YELLOW
    } else {
        LGREEN
    }
}

fn audio_count_short(n: u64) -> String {
    if n < 10_000 {
        format!("{n}")
    } else if n < 1_000_000 {
        let k = (n / 1_000).min(999);
        let rounded = if k < 100 {
            ((k + 2) / 5) * 5
        } else {
            (((k + 5) / 10) * 10).min(999)
        };
        format!("{rounded}k")
    } else {
        format!("{}M", (n / 1_000_000).min(999))
    }
}

fn draw_audio_bar(f: &mut Frame, x: i32, y: i32, w: i32, h: i32, frac: f32) {
    if w <= 2 || h <= 2 {
        return;
    }
    f.fill(x, y, w, h, 0x000810);
    f.rect(x, y, w, h, PANEL_LINE_DIM);
    let inner = w - 2;
    let filled = (frac.clamp(0.0, 1.0) * inner as f32).round() as i32;
    let denom = (inner - 1).max(1) as f32;
    for px in 0..filled {
        let t = px as f32 / denom;
        let col = if t >= 0.85 {
            LRED
        } else if t >= 0.60 {
            YELLOW
        } else {
            LGREEN
        };
        f.vline(x + 1 + px, y + 1, h - 2, col);
    }
}

fn draw_right_text(f: &mut Frame, right_x: i32, y: i32, s: &str, col: u32) {
    let w = s.chars().count() as i32 * 8;
    f.text(right_x - w, y, s, col);
}

/// Compact always-visible audio diagnostics strip between Instruments and
/// Mixer. Clicking anywhere opens the Audio Monitor & Limiter dialog.
fn draw_audio_strip(f: &mut Frame, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let ox = SIDEBAR_X + 2;
    let oy = SIDEBAR_AUDIO_Y;
    let ow = SIDEBAR_W - 4;
    let oh = SIDEBAR_AUDIO_H;
    f.fill(ox, oy, ow, oh, 0x000814);
    f.rect(ox, oy, ow, oh, PANEL_LINE);
    let ty = oy + 4;
    let x = ox + 50;
    f.button(ox + 2, oy + 2, 44, 12, "AUDIO", LGRAY, 0x000044, false);
    spot(spots, ox, oy, ow, oh, Action::OpenAudioMonitor);

    f.text(x, ty, "DSP", LBLUE);
    draw_audio_bar(f, x + 26, oy + 5, 24, 6, eng.dsp_load.clamp(0.0, 1.0));
    let pct = (eng.dsp_load * 100.0).min(999.0).round() as u32;
    let load_col = if eng.dsp_load >= 0.85 {
        LRED
    } else if eng.dsp_load >= 0.60 {
        YELLOW
    } else {
        LGREEN
    };
    f.text(x + 52, ty, &format!("{pct:>3}%"), load_col);

    let db = eng.meter_peak_db();
    f.text(x + 86, ty, &audio_db_short(db), audio_peak_color(eng, db));

    let lim_on = eng.limiter_enabled();
    let lim_hits = eng.limiter_hits_display();
    let lim_txt = if lim_on {
        audio_count_short(lim_hits)
    } else {
        "--".to_string()
    };
    let lim_col = if !lim_on {
        DGRAY
    } else if lim_hits > 0 {
        YELLOW
    } else {
        LGRAY
    };
    f.text(x + 122, ty, "L", LBLUE);
    draw_right_text(f, x + 164, ty, &lim_txt, lim_col);

    let hard_clips = eng.hard_clip_frames_display();
    let clip_col = if hard_clips > 0 { LRED } else { DGRAY };
    f.text(x + 168, ty, "C", LBLUE);
    draw_right_text(f, x + 212, ty, &audio_count_short(hard_clips), clip_col);
}

/// Horizontal mixer fader (0..=max), with a tick marking unity (100%).
fn draw_mixer_fader(f: &mut Frame, x: i32, y: i32, w: i32, value: u8, max: u8) {
    let h = 7;
    f.fill(x, y, w, h, BLACK);
    let ratio = (value.min(max) as f32 / max.max(1) as f32).clamp(0.0, 1.0);
    let filled = ((ratio * w as f32).round() as i32).clamp(0, w);
    if filled > 0 {
        let col = if value > 100 {
            YELLOW
        } else if value == 0 {
            DGRAY
        } else {
            LCYAN
        };
        f.fill(x, y, filled, h, col);
    }
    f.rect(x, y, w, h, PANEL_LINE_DIM);
    let unity = x + ((100.0 / max.max(1) as f32) * w as f32).round() as i32;
    f.vline(unity, y - 1, h + 2, 0x7799BB);
}

// ---------------------------------------------------------------------------
// Persistent right sidebar (orders, mixer, inspector)
// ---------------------------------------------------------------------------

fn draw_sidebar(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    f.fill(SIDEBAR_X, SIDEBAR_Y, SIDEBAR_W, SIDEBAR_H, 0x00000C);
    f.vline(SIDEBAR_X, SIDEBAR_Y, SIDEBAR_H, PANEL_LINE);

    // ---- Instruments ----------------------------------------------------
    let ox = SIDEBAR_X + 2;
    let oy = SIDEBAR_INSTRUMENTS_Y;
    let ow = SIDEBAR_W - 4;
    let oh = SIDEBAR_INSTRUMENTS_H;
    let total = module.instruments.len().min(MAX_INSTRUMENTS).max(1);
    let visible = SIDEBAR_INSTRUMENTS_VISIBLE;
    let selected_idx = (app.selected_instrument.saturating_sub(1) as usize).min(total - 1);
    let scroll = app.side_instr_scroll.min(total.saturating_sub(visible));
    let first = scroll + 1;
    let last = (scroll + visible).min(total);
    f.panel(
        ox,
        oy,
        ow,
        oh,
        &format!("INSTRUMENTS {:02X}-{:02X}/{:02X}", first, last, total),
        YELLOW,
    );
    let ly = oy + 12;
    let rh = SIDEBAR_INSTRUMENTS_ROW_H;
    for i in 0..visible {
        let idx = scroll + i;
        if idx >= total {
            break;
        }
        let ins = &module.instruments[idx];
        let sel = idx == selected_idx;
        let ry = ly + i as i32 * rh;
        let has_any = ins.has_samples()
            || !ins.name.is_empty()
            || ins.samples.iter().any(|s| !s.name.is_empty());
        let bg = if sel {
            CURSOR_BG
        } else if i % 2 == 0 {
            0x000C1C
        } else {
            PANEL_BG
        };
        f.fill(ox + 2, ry, ow - 14, rh, bg);
        if sel {
            f.fill(ox + 2, ry, 2, rh, YELLOW);
        }
        let marker = if sel { ">" } else { " " };
        let display_name = if !ins.name.is_empty() {
            ins.name.as_str()
        } else if let Some(s) = ins.samples.iter().find(|s| !s.name.is_empty()) {
            s.name.as_str()
        } else if ins.has_samples() {
            "(unnamed)"
        } else {
            "--"
        };
        let sc = if ins.has_samples() {
            let n = ins.samples.iter().filter(|s| !s.data.is_empty()).count();
            format!("{:>2}s", n)
        } else {
            "   ".to_string()
        };
        let txt = format!(
            "{} {:02X} {:<22} {}",
            marker,
            idx + 1,
            take_chars(display_name, 22),
            sc
        );
        let col = if sel {
            YELLOW
        } else if has_any {
            LGRAY
        } else {
            DGRAY
        };
        f.text(ox + 5, ry, &txt, col);
        spot(
            spots,
            ox + 2,
            ry,
            ow - 14,
            rh,
            Action::InstrumentSelect(idx),
        );
    }
    f.scrollbar_v(
        SIDEBAR_INSTRUMENTS_SCROLL_X,
        SIDEBAR_INSTRUMENTS_SCROLL_Y,
        SIDEBAR_INSTRUMENTS_SCROLL_W,
        SIDEBAR_INSTRUMENTS_SCROLL_H,
        total,
        visible,
        scroll,
    );

    draw_audio_strip(f, eng, spots);

    // ---- Mixer ----------------------------------------------------------
    let my = SIDEBAR_MIXER_Y;
    let mh = SIDEBAR_MIXER_H;
    let channels = module.channels.max(1);
    let pages = channels.div_ceil(SIDEBAR_MIX_CHANNELS).max(1);
    let page = app.ch_page.min(pages - 1);
    let first = page * SIDEBAR_MIX_CHANNELS;
    let last = (first + SIDEBAR_MIX_CHANNELS).min(channels);
    f.panel(
        ox,
        my,
        ow,
        mh,
        &format!("MIXER CH {}-{}/{}", first + 1, last, channels),
        YELLOW,
    );
    for slot in 0..SIDEBAR_MIX_CHANNELS {
        let ch = first + slot;
        if ch >= channels {
            break;
        }
        let ry = SIDEBAR_MIX_Y + slot as i32 * SIDEBAR_MIX_ROW_H;
        if slot % 2 == 0 {
            f.fill(ox + 2, ry, ow - 4, SIDEBAR_MIX_ROW_H - 1, 0x060C1C);
        }
        let muted = eng.mute.get(ch).copied().unwrap_or(false);
        let soloed = eng.solo.get(ch).copied().unwrap_or(false);
        let num_col = if muted {
            RED
        } else if soloed {
            YELLOW
        } else if app.screen == Screen::Pattern && ch == app.cursor_channel {
            WHITE
        } else {
            LCYAN
        };
        f.text(SIDEBAR_MIX_CH_X, ry + 4, &format!("{:02}", ch + 1), num_col);
        let (ntxt, ncol) = if eng.playing && eng.channel_is_active(ch) {
            let n = eng.channel_note(ch);
            if n > 0 && n < NOTE_OFF {
                (note_to_string(n), LGRAY)
            } else {
                ("...".into(), DGRAY)
            }
        } else {
            ("...".into(), DGRAY)
        };
        f.text(SIDEBAR_MIX_NOTE_X, ry + 4, &ntxt, ncol);
        let ins = eng.channel_instrument(ch);
        f.text(
            SIDEBAR_MIX_INS_X,
            ry + 4,
            &format!("I{:02X}", ins),
            if ins > 0 { LGRAY } else { DGRAY },
        );
        let vol = eng.channel_volume.get(ch).copied().unwrap_or(100);
        let vcol = if vol == 0 {
            DGRAY
        } else if muted {
            RED
        } else if vol > 100 {
            YELLOW
        } else if vol < 100 {
            LBLUE
        } else {
            LGRAY
        };
        f.text(SIDEBAR_MIX_VOL_TEXT_X, ry + 4, &format!("{:3}", vol), vcol);
        spot(
            spots,
            SIDEBAR_MIX_VOL_TEXT_X,
            ry,
            SIDEBAR_MIX_VOL_TEXT_W,
            SIDEBAR_MIX_ROW_H,
            Action::MixerVolumeReset(ch),
        );
        draw_mixer_fader(
            f,
            SIDEBAR_MIX_VOL_BAR_X,
            ry + 4,
            SIDEBAR_MIX_VOL_BAR_W,
            vol,
            MAX_CHANNEL_VOLUME,
        );
        let level = if eng.playing && !eng.is_muted_by_user(ch) {
            eng.vu_l[ch].max(eng.vu_r[ch])
        } else {
            0.0
        };
        f.vu_bar(
            SIDEBAR_MIX_VU_X,
            ry + 5,
            SIDEBAR_MIX_VU_X + SIDEBAR_MIX_VU_W,
            level,
            true,
        );
        f.button(
            SIDEBAR_MIX_MUTE_X,
            ry + 1,
            SIDEBAR_MIX_BTN_W,
            14,
            "M",
            WHITE,
            0x000066,
            muted,
        );
        spot(
            spots,
            SIDEBAR_MIX_MUTE_X,
            ry + 1,
            SIDEBAR_MIX_BTN_W,
            14,
            Action::MixerMute(ch),
        );
        f.button(
            SIDEBAR_MIX_SOLO_X,
            ry + 1,
            SIDEBAR_MIX_BTN_W,
            14,
            "S",
            WHITE,
            0x000066,
            soloed,
        );
        spot(
            spots,
            SIDEBAR_MIX_SOLO_X,
            ry + 1,
            SIDEBAR_MIX_BTN_W,
            14,
            Action::MixerSolo(ch),
        );
    }
    // Master output strip in the panel footer.
    let master = eng.master_volume;
    f.hline(ox + 2, SIDEBAR_MASTER_Y - 1, ow - 4, PANEL_LINE_DIM);
    f.text(SIDEBAR_MIX_CH_X, SIDEBAR_MASTER_Y + 2, "MSTR", YELLOW);
    f.button(
        SIDEBAR_MASTER_DEC_X,
        SIDEBAR_MASTER_Y,
        SIDEBAR_MASTER_STEP_W,
        SIDEBAR_MASTER_H,
        "-",
        WHITE,
        0x000066,
        false,
    );
    spot(
        spots,
        SIDEBAR_MASTER_DEC_X,
        SIDEBAR_MASTER_Y,
        SIDEBAR_MASTER_STEP_W,
        SIDEBAR_MASTER_H,
        Action::MixerMasterStep(-5),
    );
    let mcol = if master == 0 {
        DGRAY
    } else if master > 100 {
        YELLOW
    } else if master < 100 {
        LBLUE
    } else {
        LGRAY
    };
    f.fill(
        SIDEBAR_MASTER_VAL_X,
        SIDEBAR_MASTER_Y + 1,
        SIDEBAR_MASTER_VAL_W,
        SIDEBAR_MASTER_H - 2,
        BLACK,
    );
    f.rect(
        SIDEBAR_MASTER_VAL_X,
        SIDEBAR_MASTER_Y + 1,
        SIDEBAR_MASTER_VAL_W,
        SIDEBAR_MASTER_H - 2,
        PANEL_LINE_DIM,
    );
    f.text(
        SIDEBAR_MASTER_VAL_X + 1,
        SIDEBAR_MASTER_Y + 2,
        &format!("{:3}%", master),
        mcol,
    );
    spot(
        spots,
        SIDEBAR_MASTER_VAL_X,
        SIDEBAR_MASTER_Y,
        SIDEBAR_MASTER_VAL_W,
        SIDEBAR_MASTER_H,
        Action::MixerMasterReset,
    );
    f.button(
        SIDEBAR_MASTER_INC_X,
        SIDEBAR_MASTER_Y,
        SIDEBAR_MASTER_STEP_W,
        SIDEBAR_MASTER_H,
        "+",
        WHITE,
        0x000066,
        false,
    );
    spot(
        spots,
        SIDEBAR_MASTER_INC_X,
        SIDEBAR_MASTER_Y,
        SIDEBAR_MASTER_STEP_W,
        SIDEBAR_MASTER_H,
        Action::MixerMasterStep(5),
    );
    draw_mixer_fader(
        f,
        SIDEBAR_MASTER_BAR_X,
        SIDEBAR_MASTER_Y + 2,
        SIDEBAR_MASTER_BAR_W,
        master,
        MAX_MASTER_VOLUME,
    );
    // Master FX rack button doubles as the "FX active" indicator.
    let fx = eng.master_fx();
    let fx_active = fx.is_active();
    let fx_fg = if fx_active {
        LGREEN
    } else if fx.any_module_on() {
        YELLOW
    } else {
        LGRAY
    };
    f.button(
        SIDEBAR_MASTER_FX_X,
        SIDEBAR_MASTER_Y,
        SIDEBAR_MASTER_FX_W,
        SIDEBAR_MASTER_H,
        "FX",
        fx_fg,
        if fx_active { 0x0A3A1A } else { 0x000066 },
        false,
    );
    if fx_active {
        f.rect(
            SIDEBAR_MASTER_FX_X,
            SIDEBAR_MASTER_Y,
            SIDEBAR_MASTER_FX_W,
            SIDEBAR_MASTER_H,
            LGREEN,
        );
    }
    spot(
        spots,
        SIDEBAR_MASTER_FX_X,
        SIDEBAR_MASTER_Y,
        SIDEBAR_MASTER_FX_W,
        SIDEBAR_MASTER_H,
        Action::OpenMasterFx,
    );

    // ---- Inspector ------------------------------------------------------
    let iy = SIDEBAR_INSPECTOR_Y;
    let ih = SIDEBAR_INSPECTOR_H;
    f.panel(ox, iy, ow, ih, "INSPECTOR", YELLOW);
    let ix = SIDEBAR_X + 8;
    let state_line = if eng.playing {
        if eng.paused {
            match eng.mode {
                PlayMode::Song => "PAUSED SONG",
                PlayMode::Pattern => "PAUSED PTN",
                PlayMode::Jam => "PAUSED JAM",
            }
        } else {
            match eng.mode {
                PlayMode::Song => "PLAY SONG",
                PlayMode::Pattern => "PLAY PTN",
                PlayMode::Jam => "PLAY JAM",
            }
        }
    } else {
        "STOPPED"
    };
    let engine_line = format!(
        "{}  {}",
        if module.linear() {
            "XM-LINEAR"
        } else {
            "PT-AMIGA"
        },
        state_line
    );
    f.text_lim(ix, iy + 14, &engine_line, LGRAY, 38);

    let mut info: Vec<String> = Vec::new();
    let tips: &[&str] = match app.screen {
        Screen::Pattern => {
            let pat_idx = app.current_pattern_index(module);
            let pat = module.pattern_at(pat_idx);
            let rows = pat.map(|p| p.rows).unwrap_or(64);
            let row = app.cursor_row.min(rows.saturating_sub(1));
            let ch = app.cursor_channel.min(module.channels.saturating_sub(1));
            let cell = pat
                .map(|p| p.get(row, ch, module.channels))
                .unwrap_or_default();
            let mut ctext = String::new();
            ctext.extend(note_label(cell.note));
            ctext.extend(cell.instrument_label());
            ctext.extend(cell.volume_label());
            ctext.extend(cell.effect_label());
            let sel_order = app
                .selected_order
                .min(module.orders.len().saturating_sub(1));
            info.push(format!(
                "ORD {:02X}  PAT {:02X}  ROW {:02X}  CH {:02X}",
                sel_order,
                pat_idx,
                row,
                ch + 1
            ));
            info.push(format!(
                "CELL {}  OCT {}  {}",
                ctext,
                app.octave,
                if app.edit_mode { "EDIT" } else { "JAZZ" }
            ));
            let sel_txt = match app.pattern_sel {
                Some(sel) => {
                    let (r0, r1, c0, c1) = sel.bounds();
                    format!("{}x{}", r1 - r0 + 1, c1 - c0 + 1)
                }
                None => "--".into(),
            };
            let clip_txt = match &app.pattern_clip {
                Some(clip) if clip.scope != CopyScope::All => {
                    format!("{}x{} {}", clip.rows, clip.cols, clip.scope.label())
                }
                Some(clip) => format!("{}x{}", clip.rows, clip.cols),
                None => "--".into(),
            };
            info.push(format!(
                "SEL {}  CLIP {}  UNDO {}",
                sel_txt,
                clip_txt,
                app.undo.len()
            ));
            info.push(format!(
                "FOLLOW {}  PAT {}  CP {}",
                if app.follow_playback { "ON" } else { "OFF" },
                rows,
                app.copy_scope.label()
            ));
            &[
                "Shift+Arrows select block",
                "Ctrl+C/X/V block  +Shift track",
                "Ctrl+Shift+F scope Ctrl+E interp",
                "Ctrl+P Tools  Enter FX Assist",
                "Ctrl+H chord  Ctrl+W wrap",
            ]
        }
        Screen::Instrument => {
            let ins_num = app.current_instrument_number();
            let ins = module.instruments.get((ins_num - 1) as usize);
            let n = ins.map(|i| i.samples.len()).unwrap_or(0);
            info.push(format!(
                "INS {:02X}  SAMPLES {}/16  ENV {}",
                ins_num,
                n,
                match app.env_edit {
                    EnvKind::Vol => "VOL",
                    EnvKind::Pan => "PAN",
                }
            ));
            if let Some(i) = ins {
                let env = app.active_env(i);
                info.push(format!(
                    "ENV PTS {}/12  FLAGS {:X}",
                    env.points.len(),
                    env.flags
                ));
                if let Some(s) = i.samples.get(app.selected_sample) {
                    info.push(format!(
                        "SMP {:02X}  {} fr  {} bit  VOL {:02X}",
                        app.selected_sample,
                        s.data.len(),
                        s.bits,
                        s.volume
                    ));
                    info.push(format!(
                        "LOOP {:?}  START {}  LEN {}",
                        s.loop_type, s.loop_start, s.loop_length
                    ));
                } else {
                    info.push("No sample selected".into());
                }
            }
            &[
                "Piano keys Z-M / Q-U preview",
                "Click graph: add/drag points",
                "Drag sample map cells",
                "Shift+V/P/E/S/L envelope keys",
                "Ctrl+I imports WAV sample",
            ]
        }
        Screen::Sample => {
            let ins_num = app.current_instrument_number();
            let ins = module.instruments.get((ins_num - 1) as usize);
            let n = ins.map(|i| i.samples.len()).unwrap_or(0);
            info.push(format!(
                "INS {:02X}  SMP {}/{}",
                ins_num,
                if n == 0 { 0 } else { app.selected_sample + 1 },
                n
            ));
            if let Some(s) = ins.and_then(|i| i.samples.get(app.selected_sample)) {
                let end = s.loop_start.saturating_add(s.loop_length);
                info.push(format!("LEN {} fr  {} bit", s.data.len(), s.bits));
                info.push(format!("LOOP {:?}  {}..{}", s.loop_type, s.loop_start, end));
                match app.wave_sel {
                    Some((a, b)) if b > a => info.push(format!("SEL {}..{} ({} fr)", a, b, b - a)),
                    _ => info.push("SEL none (drag waveform)".into()),
                }
            } else {
                info.push("No sample selected".into());
            }
            &[
                "Piano keys preview sample",
                "Drag waveform to select",
                "Drag top lane to set loop",
                "LoopSel uses selection",
                "Delete clears selection",
            ]
        }
        Screen::Orders => {
            info.push(format!(
                "SPEED {}  BPM {}  GVOL {}",
                module.speed, module.bpm, eng.global_volume
            ));
            info.push(format!(
                "CH {}  PAT {}  ORD {}",
                module.channels,
                module.patterns.len(),
                module.orders.len()
            ));
            let cur_order = app
                .selected_order
                .min(module.orders.len().saturating_sub(1));
            let cur_pat = module.orders.get(cur_order).copied().unwrap_or(0) as usize;
            info.push(format!(
                "SELECTED ORD {:02X} -> P{:02X}",
                cur_order, cur_pat
            ));
            info.push(format!(
                "RESTART ORD {:02X}  {}",
                module.restart_pos,
                if module.linear() { "XM" } else { "PT" }
            ));
            &[
                "Ins/Del add/remove order",
                "Ctrl+Up/Down move order",
                "Ctrl+M exports ProTracker MOD",
                "F5/F6/F7 playback",
            ]
        }
        Screen::Arranger => {
            let total = module.orders.len().max(1);
            let slot = app.selected_order.min(total - 1);
            let ch = app.cursor_channel.min(module.channels.saturating_sub(1));
            let primary = module.pattern_for_order(slot);
            let lane = module.lane_ref(slot, ch);
            let lane_txt = match lane {
                LaneRef::Primary => format!("Primary P{:02X}", primary),
                LaneRef::Off => "OFF".to_string(),
                LaneRef::Pattern(p) => format!("Pattern P{:02X}", p),
            };
            info.push(format!(
                "SLOT {:02X}/{:02X}  PRIMARY P{:02X}",
                slot, total, primary
            ));
            info.push(format!("LANE CH{:02X} -> {}", ch + 1, lane_txt));
            info.push(format!(
                "OVERRIDES {}  CHANNELS {}",
                module.arranger_override_count(),
                module.channels
            ));
            info.push(format!(
                "STORE: {}",
                if module
                    .path
                    .as_ref()
                    .and_then(|p| p.extension())
                    .map(|e| e.eq_ignore_ascii_case("loomtrak"))
                    .unwrap_or(false)
                {
                    "LOOMTRAK PROJECT"
                } else {
                    "XM/MOD (flatten save)"
                }
            ));
            &[
                "Enter/click picks lane source",
                "Del primary  O off",
                "Ins +slot  Ctrl+Del -slot",
                "Ctrl+Shift+S save project",
                "Ctrl+Shift+M this arranger",
            ]
        }
        Screen::Jam => {
            let total = module.orders.len().max(1);
            let pages = app.jam_page_count(total);
            let page = app.jam_page.min(pages - 1);
            let scale_name = JAM_SCALES[app.jam_scale % JAM_SCALES.len()].0;
            let root_name = JAM_ROOT_NAMES[(app.jam_root % 12) as usize];
            info.push(format!(
                "SCALE {} {}  LOCK {}",
                root_name,
                scale_name,
                if app.jam_scale_lock { "ON" } else { "OFF" }
            ));
            info.push(format!(
                "PAGE {}/{}  CLIPS {}  NEXT {}",
                page + 1,
                pages,
                total,
                match eng.queued_jam_order {
                    Some(o) if eng.playing && eng.mode == PlayMode::Jam => format!("{:02X}", o),
                    _ => "--".to_string(),
                }
            ));
            info.push(format!(
                "SELECTED CLIP {:02X}  {:>4}",
                app.selected_order.min(total.saturating_sub(1)),
                if eng.playing && eng.mode == PlayMode::Jam {
                    format!("POS {:02X}", eng.song_pos)
                } else {
                    "IDLE".into()
                }
            ));
            info.push(format!(
                "PREVIEW {}",
                match app.jam_last_note {
                    Some(n) if n > 0 && n < NOTE_OFF => note_to_string(n),
                    _ => "---".to_string(),
                }
            ));
            &[
                "Click=queue Shift+click=launch",
                "Enter launches selected clip",
                "Piano keys preview in scale",
                "Left/Right change clip page",
            ]
        }
        Screen::Help => {
            info.push(format!("LoomTrak {}", env!("CARGO_PKG_VERSION")));
            info.push("Dual-engine retro tracker".into());
            info.push(format!("UI logical canvas {}x{}", SCREEN_W, SCREEN_H));
            info.push("Default window 1920x1080".into());
            &[
                "F2-F4 editor screens",
                "F9 open  F10 save XM",
                "F11 WAV  Ctrl+M MOD",
                "Window is resizable (16:9)",
            ]
        }
        Screen::Tutorial => {
            let total = tutorial::step_count();
            let step = app.tutorial_step.min(total.saturating_sub(1));
            let item = &tutorial::STEPS[step];
            info.push(format!("LESSON {:02}/{:02}", step + 1, total));
            info.push(format!("TOPIC {}", take_chars(item.title, 28)));
            if let Some(target) = item.target {
                info.push(format!("OPEN {}", target.title()));
            }
            info.push("Ctrl+T reopens at this step".into());
            &[
                "Left/Right change lesson",
                "Enter next  Esc exit",
                "Open button jumps to editor",
                "Ctrl+T returns to tour",
                "F1 opens contextual help",
            ]
        }
        Screen::Visualizer => {
            info.push(format!(
                "CRT {}  OUT {}",
                app.crt.label(),
                if app.crt.enabled && app.crt_factor >= 2 {
                    "1920x1080"
                } else {
                    "960x540"
                }
            ));
            info.push(format!("STEREO COR {:+.2}", app.vis.correlation));
            info.push(format!("SKIN {}", app.skin.name().to_ascii_uppercase()));
            &[
                "Click a scope to mute it",
                "Ctrl+G cycles CRT looks",
                "CRT panel: - / + or bar",
                "Ctrl+Shift+G cycles skins",
                "Deck SCOPE click: spectrum",
            ]
        }
        Screen::Beat => {
            info.extend(beat::inspector_lines(app, eng));
            beat::INSPECTOR_TIPS
        }
        Screen::Acid => acid_lab::inspector(app, eng, &mut info),
    };
    let screen_name = match app.screen {
        Screen::Pattern => "PATTERN",
        Screen::Instrument => "INSTRUMENT",
        Screen::Sample => "SAMPLE",
        Screen::Orders => "ORDERS",
        Screen::Arranger => "ARRANGER",
        Screen::Jam => "LIVE JAM",
        Screen::Help => "HELP",
        Screen::Tutorial => "TUTORIAL",
        Screen::Visualizer => "VISUALIZER",
        Screen::Beat => "BEAT LAB",
        Screen::Acid => "ACID LAB",
    };
    info.insert(0, format!("SCREEN {}", screen_name));
    let text_chars = ((ow - 14) / 8).max(16) as usize;
    for (i, line) in info.iter().take(5).enumerate() {
        f.text_lim(ix, iy + 24 + i as i32 * 10, line, LCYAN, text_chars);
    }
    f.hline(ix, iy + 70, ow - 12, PANEL_LINE_DIM);
    for (i, line) in tips.iter().take(5).enumerate() {
        f.text_lim(ix, iy + 77 + i as i32 * 10, line, 0x446688, text_chars);
    }
    // Global Undo/Redo buttons always available at the bottom of the Inspector.
    let uy = iy + ih - 14;
    let undo_label = format!("UNDO {}  Ctrl+Z", app.undo.len());
    let redo_label = format!("REDO {}  Ctrl+Y", app.redo.len());
    let bw = (ow - 16 - 4) / 2;
    let bx1 = SIDEBAR_X + 8;
    let bx2 = bx1 + bw + 4;
    f.button(
        bx1,
        uy,
        bw,
        12,
        &undo_label,
        if app.can_undo() { LGRAY } else { DGRAY },
        0x000044,
        false,
    );
    spot(spots, bx1, uy, bw, 12, Action::Undo);
    f.button(
        bx2,
        uy,
        bw,
        12,
        &redo_label,
        if app.can_redo() { LGRAY } else { DGRAY },
        0x000044,
        false,
    );
    spot(spots, bx2, uy, bw, 12, Action::Redo);
}

/// Live sample-preview waveform: loop region shading, grid, two-tone waveform
/// and an animated playhead. Used by the Instrument screen bottom preview.
#[allow(clippy::too_many_arguments)]
fn draw_preview_waveform(
    f: &mut Frame,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    smp: &Sample,
    selection: Option<(usize, usize)>,
    play_frame: Option<f64>,
) {
    if w <= 0 || h <= 0 || smp.data.is_empty() {
        return;
    }
    let len = smp.data.len();
    f.fill(x, y, w, h, 0x000810);
    // Loop region background.
    if smp.has_valid_loop() {
        let x0 = sample_to_px(smp.loop_start as usize, len, x, w).clamp(x, x + w - 1);
        let x1 = sample_to_px(smp.loop_end(), len, x, w).clamp(x, x + w - 1);
        let (a, b) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        f.fill(a, y, (b - a).max(1), h, 0x0A2038);
    }
    // Selection background (normally empty on F3, kept in sync with F4).
    if let Some((a, b)) = selection {
        if b > a && b <= len {
            let x0 = sample_to_px(a, len, x, w).clamp(x, x + w - 1);
            let x1 = sample_to_px(b, len, x, w).clamp(x, x + w - 1);
            f.fill(x0.min(x1), y, (x1 - x0).abs().max(1), h, 0x272600);
        }
    }
    // Subtle grid + center/quarter lines.
    for k in 1..8 {
        f.vline(x + k * w / 8, y, h, 0x0E1E32);
    }
    let cy = y + h / 2;
    f.hline(x, cy, w, 0x183654);
    f.hline(x, y + h / 4, w, 0x0A182A);
    f.hline(x, y + 3 * h / 4, w, 0x0A182A);

    // Two-tone min/max waveform: muted teal body with bright cyan peak edges.
    let amp = (h as f32 / 2.0 - 2.0).max(1.0);
    for px in 0..w {
        let start = px as usize * len / w as usize;
        let mut end = (px as usize + 1) * len / w as usize;
        if end <= start {
            end = (start + 1).min(len);
        }
        if start >= len {
            break;
        }
        let mut mn = f32::INFINITY;
        let mut mx = f32::NEG_INFINITY;
        for &v in &smp.data[start..end.min(len)] {
            if v < mn {
                mn = v;
            }
            if v > mx {
                mx = v;
            }
        }
        if !mn.is_finite() {
            continue;
        }
        let y0 = cy - (mx.clamp(-1.0, 1.0) * amp).round() as i32;
        let y1 = cy - (mn.clamp(-1.0, 1.0) * amp).round() as i32;
        let (ya, yb) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        if yb - ya >= 2 {
            f.vline(x + px, ya + 1, yb - ya - 1, 0x187E8E);
            f.pixel(x + px, ya, LCYAN);
            f.pixel(x + px, yb, LCYAN);
        } else {
            f.vline(x + px, ya, yb - ya + 1, LCYAN);
        }
    }

    // Loop boundary markers (dashed) on top of waveform.
    if smp.has_valid_loop() {
        let x0 = sample_to_px(smp.loop_start as usize, len, x, w).clamp(x, x + w - 1);
        let x1 = sample_to_px(smp.loop_end(), len, x, w).clamp(x, x + w - 1);
        for yy in (y..y + h).step_by(3) {
            f.pixel(x0, yy, LBLUE);
            f.pixel(x1, yy, LBLUE);
        }
        f.fill(x0.saturating_sub(1).max(x), y, 3, 3, LBLUE);
        f.fill(x1.saturating_sub(1).max(x), y, 3, 3, LBLUE);
    }

    // Selection edges.
    if let Some((a, b)) = selection {
        if b > a && b <= len {
            let x0 = sample_to_px(a, len, x, w).clamp(x, x + w - 1);
            let x1 = sample_to_px(b, len, x, w).clamp(x, x + w - 1);
            f.vline(x0, y, h, YELLOW);
            f.vline(x1, y, h, YELLOW);
        }
    }

    // Animated playhead.
    if let Some(pos) = play_frame {
        let frac = (pos / len as f64).clamp(0.0, 0.999_999);
        let px = x + (frac * (w - 1) as f64).round() as i32;
        let px = px.clamp(x, x + w - 1);
        // Dark 1px shadow, then bright line and a top cap.
        if px + 1 < x + w {
            f.vline(px + 1, y, h, 0x4A3D00);
        }
        f.vline(px, y, h, YELLOW);
        f.fill((px - 2).max(x), y, 5.min(x + w - (px - 2).max(x)), 3, WHITE);
    }
}

fn draw_instrument_bottom(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    let ins_num = app.current_instrument_number();
    let ins = &module.instruments[(ins_num - 1) as usize];
    let x = 4;
    let y = BOTTOM_PANEL_Y;
    let w = MAIN_W - 8;
    let h = BOTTOM_PANEL_H;
    let smp = ins.samples.get(app.selected_sample);
    let title_name = smp
        .map(|s| {
            if s.name.is_empty() {
                "(unnamed)"
            } else {
                s.name.as_str()
            }
        })
        .unwrap_or("(no sample)");
    f.panel(
        x,
        y,
        w,
        h,
        &format!(
            "SAMPLE PREVIEW  SMP {:02X}  {}",
            app.selected_sample,
            take_chars(title_name, 22)
        ),
        YELLOW,
    );
    let wx = x + 6;
    let ww = w - 12;
    match smp {
        Some(s) if !s.data.is_empty() => {
            let len = s.data.len();
            let sel = app.wave_sel.filter(|(a, b)| *b <= len && b > a);
            let play_pos = eng.preview_sample_pos(ins_num, app.selected_sample);
            let playing = play_pos.is_some();
            let loop_txt = if s.has_valid_loop() {
                format!(
                    "LOOP {} {}+{}",
                    s.loop_type.label(),
                    s.loop_start,
                    s.loop_length
                )
            } else {
                "ONE-SHOT".to_string()
            };
            let info = if let Some(pos) = play_pos {
                let pct = ((pos / len as f64) * 100.0).round() as i32;
                format!(
                    "PLAY  FRAME {:05}/{} ({:3}%)  {}",
                    pos.round() as usize,
                    len,
                    pct,
                    loop_txt
                )
            } else {
                let secs = len as f64 / 8363.0;
                format!("READY  LEN {} fr  {:.2}s  {}", len, secs, loop_txt)
            };
            let bw = 100;
            let bx = wx + ww - bw;
            let by = y + 12;
            f.text_lim(
                wx,
                y + 14,
                &info,
                if playing { YELLOW } else { LGRAY },
                ((bx - 8 - wx) / 8).max(8) as usize,
            );
            f.button(
                bx,
                by,
                bw,
                13,
                if playing {
                    "STOP [Space]"
                } else {
                    "PLAY [Space]"
                },
                WHITE,
                0x000066,
                playing,
            );
            spot(spots, bx, by, bw, 13, Action::ToggleSamplePreview);

            let wy = y + 28;
            let wh = h - 34;
            f.fill(wx, wy, ww, wh, 0x000810);
            draw_preview_waveform(f, wx + 1, wy + 1, ww - 2, wh - 2, s, sel, play_pos);
            f.rect(wx, wy, ww, wh, PANEL_LINE_DIM);
            // Clicking the waveform itself toggles preview too.
            spot(spots, wx, wy, ww, wh, Action::ToggleSamplePreview);
        }
        Some(_) => {
            let wy = y + 14;
            let wh = h - 20;
            f.fill(wx, wy, ww, wh, 0x000810);
            f.rect(wx, wy, ww, wh, PANEL_LINE_DIM);
            f.text_center(wx + ww / 2, wy + wh / 2 - 4, "EMPTY SAMPLE", DGRAY);
        }
        None => {
            let wy = y + 14;
            let wh = h - 20;
            f.fill(wx, wy, ww, wh, 0x000810);
            f.rect(wx, wy, ww, wh, PANEL_LINE_DIM);
            f.text_center(wx + ww / 2, wy + wh / 2 - 8, "NO SAMPLE SELECTED", DGRAY);
            f.text_center(
                wx + ww / 2,
                wy + wh / 2 + 6,
                "Use the sample list above, or F4 to import a WAV",
                0x446688,
            );
        }
    }
}

fn draw_sample_stats(f: &mut Frame, app: &App, eng: &Engine) {
    let module = &eng.module;
    let ins_num = app.current_instrument_number();
    let ins = &module.instruments[(ins_num - 1) as usize];
    let x = 4;
    let y = BOTTOM_PANEL_Y;
    let w = MAIN_W - 8;
    let h = BOTTOM_PANEL_H;
    f.panel(
        x,
        y,
        w,
        h,
        &format!("SAMPLE STATS  SMP {:02X}", app.selected_sample),
        YELLOW,
    );
    let ix = 10;
    let iy = y + 14;
    match ins.samples.get(app.selected_sample) {
        Some(s) if !s.data.is_empty() => {
            let len = s.data.len();
            let mut sum = 0.0f64;
            let mut sumsq = 0.0f64;
            let mut peak = 0.0f32;
            let mut zc = 0usize;
            let mut prev_pos: Option<bool> = None;
            for &v in &s.data {
                let vf = v as f64;
                sum += vf;
                sumsq += vf * vf;
                if v.abs() > peak {
                    peak = v.abs();
                }
                let pos = v >= 0.0;
                if let Some(p) = prev_pos {
                    if p != pos {
                        zc += 1;
                    }
                }
                prev_pos = Some(pos);
            }
            let mean = sum / len as f64;
            let rms = (sumsq / len as f64).sqrt();
            let secs = len as f64 / 8363.0;
            f.text_lim(
                ix,
                iy,
                &format!("Frames {}  {:.2}s @ C-4  Peak {:.2}", len, secs, peak),
                LGRAY,
                60,
            );
            f.text_lim(
                ix,
                iy + 12,
                &format!("RMS {:.3}  DC {:+.4}  Zero crossings {}", rms, mean, zc),
                LGRAY,
                60,
            );
            let loop_line = if s.loop_type == LoopType::None {
                "Loop OFF".to_string()
            } else {
                let end = s.loop_start.saturating_add(s.loop_length);
                format!(
                    "Loop {}  start {}  len {}  end {}",
                    s.loop_type.label(),
                    s.loop_start,
                    s.loop_length,
                    end
                )
            };
            f.text_lim(ix, iy + 24, &loop_line, LCYAN, 60);
            let sel_line = match app.wave_sel.filter(|(a, b)| b > a && *b <= len) {
                Some((a, b)) => format!(
                    "Selection {}..{}  {} frames  {:.1}% of sample",
                    a,
                    b,
                    b - a,
                    (b - a) as f32 * 100.0 / len as f32
                ),
                None => "Selection: none (drag the waveform above)".to_string(),
            };
            f.text_lim(ix, iy + 36, &sel_line, LGRAY, 60);
            f.text_lim(
                ix,
                iy + 48,
                &format!(
                    "Volume {:02X}  Finetune {}  Panning {:02X}  Bits {}  RelNote {}",
                    s.volume, s.finetune, s.panning, s.bits, s.rel_note
                ),
                LGRAY,
                60,
            );
            f.text_lim(
                ix,
                iy + 66,
                "Ops use the selection; Undo restores edits.",
                0x446688,
                60,
            );
        }
        Some(_) => {
            f.text(ix, iy, "Sample is empty. Use New or Import WAV.", DGRAY);
        }
        None => {
            f.text(
                ix,
                iy,
                "No sample selected. Use F3 (Instrument) or F4 (Sample) to create or import one.",
                DGRAY,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Help screen
// ---------------------------------------------------------------------------

fn draw_help(f: &mut Frame) {
    let left: [(&str, u32); 26] = [
        ("GLOBAL KEYS", YELLOW),
        ("F1   Context help for this screen", LGRAY),
        ("F2 Pattern  F3 Instr  F4 Sample", LGRAY),
        ("F5 Play song  F6 Pattern  F7 Cursor", LGRAY),
        ("F8 Stop  F12 Orders  Ctrl+J Live Jam", LGRAY),
        ("F9 Open F10 Save F11 WAV Ctrl+T Tour", LGRAY),
        ("Ctrl+M MOD  Ctrl+Shift+A Acid Lab", LGRAY),
        ("Ctrl+O Open  Ctrl+S Save  Ctrl+N New", LGRAY),
        ("Ctrl+Shift+D Sound Lab  Ctrl+I WAV", LGRAY),
        ("Ctrl+Z/Y Undo/Redo  Ctrl+F Follow", LGRAY),
        ("Ctrl+Up/Down Prev/next instrument", LGRAY),
        ("I Info  P Pause/Resume  Esc Stop", LGRAY),
        ("Ctrl+G CRT look  Ctrl+Shift+G Skin", LGRAY),
        ("MOUSE", YELLOW),
        ("Click tabs, clips, samples and buttons.", LGRAY),
        ("Pattern: click cell; wheel scrolls rows.", LGRAY),
        ("Channel header: click selects, Shift mutes.", LGRAY),
        ("Channels panel: wheel pages; click mutes,", LGRAY),
        ("Shift+click solos.", LGRAY),
        ("Orders list: click selects an order.", LGRAY),
        ("Jam: click=queue, Shift+click=launch.", LGRAY),
        ("", BLACK),
        ("ENGINE & EXPORT", YELLOW),
        ("Badge XM-LIN / PT-AMI or Orders>Engine:", LGRAY),
        ("switch XM linear / ProTracker periods.", LGRAY),
        ("Ctrl+M exports 4-ch 31-sample MOD.", LGRAY),
    ];
    let right: [(&str, u32); 30] = [
        ("PATTERN EDITOR", YELLOW),
        ("Space      EDIT / JAZZ (starts OFF)", LGRAY),
        ("Arrows  Row/cursor; Shift=select block", LGRAY),
        ("Tab        Next channel", LGRAY),
        ("PgUp/Dn    16 rows; Home/End first/last", LGRAY),
        ("[ / ]      Octave down/up (or - /=)", LGRAY),
        ("Ctrl+1-9/0 Edit step  Ctrl+-/= step", LGRAY),
        ("Ctrl+R     Live record on/off", LGRAY),
        ("Ins insert row  Shift+Del delete row", LGRAY),
        ("Delete     Clear cell or selection", LGRAY),
        ("Ctrl+C/X/V block copy/cut/paste", LGRAY),
        ("Ctrl+Shift+C/X/V track copy/cut/paste", LGRAY),
        ("Ctrl+Shift+F scope all/note+ins/note", LGRAY),
        ("Ctrl+P     Pattern Tools (fill/fade)", LGRAY),
        ("Ctrl+W     Pattern wrap next on/off", LGRAY),
        ("Ctrl+H     Chord mode  +Shift = type", LGRAY),
        ("Ctrl+A     Select whole pattern", LGRAY),
        ("Ctrl+E     Interpolate volume/effect", LGRAY),
        ("Ctrl+Shift+Up/Dn    Transpose +-1 note", LGRAY),
        ("Ctrl+Shift+PgUp/Dn  Transpose +-12", LGRAY),
        ("Piano low  Z S X D C V G B H N J M", LGRAY),
        ("Piano high Q 2 W 3 E R 5 T 6 Y 7 U", LGRAY),
        ("1 or `     Note off (edit mode)", LGRAY),
        ("Hex digits edit inst/vol/effect", LGRAY),
        ("VOLUME COLUMN COMMANDS", YELLOW),
        ("V=set vol  D/U=slide  F/G=fine", LGRAY),
        ("S/W=vibrato speed/depth  P=pan", LGRAY),
        ("L/R=pan slide  T=tone portamento", LGRAY),
        ("EFFECT LETTERS (e.g. 047, 448, F06)", YELLOW),
        ("0-9 A-H K L P R T X  synth: N O Q S", LGRAY),
    ];
    let mut y = 148;
    for (s, c) in left {
        if !s.is_empty() {
            f.text(8, y, s, c);
        }
        y += 9;
    }
    let mut y = 148;
    for (s, c) in right {
        if !s.is_empty() {
            f.text_lim(328, y, s, c, 39);
        }
        y += 8;
    }

    let left_more: [(&str, u32); 15] = [
        ("WINDOW & SIDEBAR", YELLOW),
        ("Drag any edge/corner to resize; 16:9.", LGRAY),
        ("Default opens 1920x1080 (960x540 x2).", LGRAY),
        ("Instruments sidebar: click/wheel.", LGRAY),
        ("Mixer: drag vol bars, M/S, wheel page.", LGRAY),
        ("MSTR = master; click value resets 100%.", LGRAY),
        ("FX / Ctrl+B = Master FX rack.", LGRAY),
        ("", BLACK),
        ("PATTERN BLOCK TIPS", YELLOW),
        ("Selections span visible channels.", LGRAY),
        ("Paste repeats block from cursor.", LGRAY),
        ("Ctrl+E interpolates between edges.", LGRAY),
        ("Transpose clamps notes to range.", LGRAY),
        ("Undo/redo covers block operations.", LGRAY),
        ("Enter opens FX Assist on any cell.", LGRAY),
    ];
    let right_more: [(&str, u32); 16] = [
        ("LIVE JAM & SCALE LOCK", YELLOW),
        ("Clips are orders; each loops.", LGRAY),
        ("Click queues; switch at boundary.", LGRAY),
        ("Shift+click launches immediately.", LGRAY),
        ("Enter launches; Space play/stop.", LGRAY),
        ("Piano keys snap to scale (LOCK).", LGRAY),
        ("", BLACK),
        ("SAMPLE EDITOR OPS", YELLOW),
        ("Drag wave=select; loop lane=loop.", LGRAY),
        ("Norm Reverse Crop Silence Fade Amp.", LGRAY),
        ("Space=preview; LoopSel=sel LoopOff=off", LGRAY),
        ("", BLACK),
        ("FILES & CLI", YELLOW),
        ("Enter confirm; Backspace parent; Tab.", LGRAY),
        ("CLI: render/info/export-mod/demo.", LGRAY),
        ("Ctrl+Shift+M Matrix  Ctrl+Shift+S Project", LGRAY),
    ];
    let mut y = 388;
    for (s, c) in left_more {
        if !s.is_empty() {
            f.text_lim(8, y, s, c, 39);
        }
        y += 9;
    }
    let mut y = 388;
    for (s, c) in right_more {
        if !s.is_empty() {
            f.text_lim(328, y, s, c, 39);
        }
        y += 8;
    }
}

// ---------------------------------------------------------------------------
// Guided tutorial (LoomTrak Academy)
// ---------------------------------------------------------------------------

fn draw_tutorial(f: &mut Frame, app: &App, spots: &mut Vec<Hotspot>) {
    let total = tutorial::step_count().max(1);
    let step_idx = app.tutorial_step.min(total - 1);
    let step = &tutorial::STEPS[step_idx];

    // Header strip with title, lesson number and progress segments.
    f.fill(0, 144, MAIN_W, 16, 0x00002A);
    f.hline(0, 159, MAIN_W, PANEL_LINE);
    f.text(8, 147, "LOOMTRAK ACADEMY  GUIDED TOUR", YELLOW);
    let prog = format!("LESSON {:02}/{:02}", step_idx + 1, total);
    let px = MAIN_W - 8 - prog.chars().count() as i32 * 8;
    f.text(px, 147, &prog, LCYAN);
    let seg_x0 = 278;
    let seg_w = ((px - 10 - seg_x0).max(40) / total as i32 - 4).max(4);
    for i in 0..total {
        let sx = seg_x0 + i as i32 * (seg_w + 4);
        if sx + seg_w >= px - 4 {
            break;
        }
        let col = if i == step_idx {
            YELLOW
        } else if i < step_idx {
            LGREEN
        } else {
            0x224466
        };
        f.fill(sx, 149, seg_w, 6, col);
    }

    // Lesson card.
    let cx = 8;
    let cy = 164;
    let cw = MAIN_W - 16;
    let ch = 326;
    f.fill(cx, cy, cw, ch, PANEL_BG);
    f.rect(cx, cy, cw, ch, PANEL_LINE);
    let tx = cx + 12;
    let tw = cw - 24;
    f.text_scaled(tx, cy + 10, step.title, YELLOW, 2);
    let step_lbl = format!("STEP {:02}", step_idx + 1);
    f.text(
        cx + cw - 12 - step_lbl.chars().count() as i32 * 8,
        cy + 14,
        &step_lbl,
        LBLUE,
    );
    f.hline(tx, cy + 30, tw, PANEL_LINE_DIM);

    // Body paragraphs.
    let max_chars = (tw / 8) as usize;
    let mut y = cy + 38;
    for para in step.body {
        for line in wrap_text(para, max_chars) {
            f.text_lim(tx, y, &line, LGRAY, max_chars);
            y += 10;
        }
        y += 5;
    }

    // Try-it box.
    let box_y = cy + 164;
    let box_h = 80;
    f.fill(tx, box_y, tw, box_h, 0x000818);
    f.rect(tx, box_y, tw, box_h, PANEL_LINE_DIM);
    f.text(tx + 8, box_y + 5, "TRY THIS", YELLOW);
    let mut ty = box_y + 17;
    for item in step.try_it {
        for (i, line) in wrap_text(&format!("- {item}"), max_chars - 4)
            .iter()
            .enumerate()
        {
            let prefix = if i == 0 { "" } else { "  " };
            f.text_lim(tx + 8, ty, &format!("{prefix}{line}"), LCYAN, max_chars - 4);
            ty += 10;
        }
    }

    // Keys strip.
    let keys_y = cy + 250;
    f.fill(tx, keys_y, tw, 26, 0x0A0A18);
    f.rect(tx, keys_y, tw, 26, PANEL_LINE_DIM);
    f.text(tx + 8, keys_y + 9, "KEYS", DGRAY);
    let mut kx = tx + 48;
    for key in step.keys {
        let kw = key.chars().count() as i32 * 8 + 12;
        if kx + kw > tx + tw - 6 {
            break;
        }
        f.fill(kx, keys_y + 5, kw, 16, 0x000044);
        f.rect(kx, keys_y + 5, kw, 16, LBLUE);
        f.text(kx + 6, keys_y + 9, key, WHITE);
        kx += kw + 6;
    }
    f.text_lim(
        tx,
        cy + 286,
        "Use buttons or Left/Right. Ctrl+T returns to this lesson.",
        0x557799,
        max_chars,
    );

    // Footer controls.
    let fy = cy + ch + 6;
    f.button(8, fy, 76, 18, "< PREV", WHITE, 0x000066, false);
    spot(spots, 8, fy, 76, 18, Action::TutorialPrev);
    let next_label = if step_idx + 1 >= total {
        "FINISH"
    } else {
        "NEXT >"
    };
    f.button(88, fy, 84, 18, next_label, WHITE, 0x000066, true);
    spot(spots, 88, fy, 84, 18, Action::TutorialNext);
    if step.target.is_some() {
        let label = format!("OPEN {} >", step.target_label);
        let bw = label.chars().count() as i32 * 8 + 16;
        f.button(178, fy, bw, 18, &label, WHITE, 0x000066, false);
        spot(spots, 178, fy, bw, 18, Action::TutorialOpenTarget);
    }
    f.button(
        MAIN_W - 8 - 84,
        fy,
        84,
        18,
        "EXIT TOUR",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, MAIN_W - 8 - 84, fy, 84, 18, Action::TutorialExit);
}

// ---------------------------------------------------------------------------
// Modal dialogs
// ---------------------------------------------------------------------------

fn darken(f: &mut Frame, factor: f32) {
    for p in f.px.iter_mut() {
        let r = ((*p >> 16) & 0xFF) as f32 * factor;
        let g = ((*p >> 8) & 0xFF) as f32 * factor;
        let b = (*p & 0xFF) as f32 * factor;
        *p = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
    }
}

fn draw_modal(f: &mut Frame, app: &App, eng: &Engine, dialog: &Dialog, spots: &mut Vec<Hotspot>) {
    darken(f, 0.42);
    match dialog {
        Dialog::Message {
            title,
            lines,
            error,
        } => draw_message_modal(f, title, lines, *error, spots),
        Dialog::Confirm { title, message, .. } => draw_confirm_modal(f, title, message, spots),
        Dialog::Prompt {
            title,
            value,
            max_len,
            help,
            ..
        } => draw_prompt_modal(f, title, value, *max_len, help, spots),
        Dialog::File(state) => draw_file_modal(f, app, eng, state, spots),
        Dialog::FxAssist(state) => draw_fx_assist_modal(f, state, spots),
        Dialog::PatternTools(state) => draw_pattern_tools_modal(f, app, state, spots),
        Dialog::SoundLab(state) => draw_sound_lab_modal(f, app, eng, state, spots),
        Dialog::WavExport => draw_wav_export_modal(f, app, spots),
        Dialog::LanePicker(state) => draw_lane_picker_modal(f, eng, state, spots),
        Dialog::SongInfo => draw_song_info_modal(f, app, eng, spots),
        Dialog::AudioMonitor => draw_audio_monitor_modal(f, eng, spots),
        Dialog::MasterFx => draw_master_fx_modal(f, app, eng, spots),
    }
}

/// Accent colour of each rack module (header text and level bars).
fn fx_module_color(m: FxModule) -> u32 {
    match m {
        FxModule::Filter => LCYAN,
        FxModule::Crusher => LMAGENTA,
        FxModule::Delay => YELLOW,
        FxModule::Reverb => LGREEN,
    }
}

fn blend_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |sh: u32| {
        let ca = ((a >> sh) & 0xFF) as f32;
        let cb = ((b >> sh) & 0xFF) as f32;
        (ca + (cb - ca) * t).round() as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Master FX rack dialog geometry (shared with tests through hotspots).
const MFX_W: i32 = 760;
const MFX_H: i32 = 322;
const MFX_COL_W: i32 = 362;
const MFX_ROW_H: i32 = 16;

fn draw_master_fx_modal(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let fx = eng.master_fx();
    let bpm = eng.bpm;
    let w = MFX_W;
    let h = MFX_H;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    modal_frame(f, spots, x, y, w, h, "MASTER FX RACK");
    let rack_live = fx.enabled;

    // ---- Rack switch + signal chain --------------------------------------
    let ry = y + 22;
    f.button(
        x + 14,
        ry,
        84,
        16,
        if rack_live { "RACK ON" } else { "BYPASS" },
        if rack_live { LGREEN } else { LRED },
        0x000044,
        rack_live && fx.any_module_on(),
    );
    spot(spots, x + 14, ry, 84, 16, Action::MasterFxToggleRack);
    let mut cx = x + 108;
    f.text(cx, ry + 4, "MSTR", DGRAY);
    cx += 34;
    for m in FxModule::ALL {
        f.text(cx, ry + 4, ">", PANEL_LINE_DIM + 0x303030);
        cx += 10;
        let on = fx.module_on(m);
        let lit = on && rack_live;
        let bw = 72;
        let (bg, fg, edge) = if lit {
            (
                blend_rgb(0x000018, fx_module_color(m), 0.28),
                WHITE,
                fx_module_color(m),
            )
        } else if on {
            (0x101828, LGRAY, DGRAY)
        } else {
            (0x05081A, DGRAY, PANEL_LINE_DIM)
        };
        f.fill(cx, ry, bw, 16, bg);
        f.rect(cx, ry, bw, 16, edge);
        // Status LED.
        f.fill(
            cx + 4,
            ry + 6,
            4,
            4,
            if lit { fx_module_color(m) } else { 0x202838 },
        );
        f.text_lim(cx + 11, ry + 4, m.label(), fg, 7);
        spot(spots, cx, ry, bw, 16, Action::MasterFxToggleModule(m));
        cx += bw + 2;
    }
    f.text(cx, ry + 4, ">", PANEL_LINE_DIM + 0x303030);
    cx += 10;
    f.text(
        cx,
        ry + 4,
        "LIMIT",
        if eng.limiter_enabled() { LGRAY } else { DGRAY },
    );
    cx += 46;
    let peak_db = eng.meter_peak_db();
    let peak_frac = ((peak_db + 48.0) / 48.0).clamp(0.0, 1.0);
    let meter_w = x + w - 14 - cx;
    if meter_w > 16 {
        draw_audio_bar(f, cx, ry + 4, meter_w, 8, peak_frac);
    }

    // ---- Presets ------------------------------------------------------------
    let py = y + 44;
    f.text(x + 14, py + 4, "PRESET", LBLUE);
    let current = fx.matching_preset();
    let n = FxPreset::ALL.len() as i32;
    let bx0 = x + 78;
    let gap = 4;
    let pbw = (x + w - 14 - bx0 - gap * (n - 1)) / n;
    for (i, p) in FxPreset::ALL.into_iter().enumerate() {
        let bx = bx0 + i as i32 * (pbw + gap);
        let label = format!("{} {}", i + 1, p.label());
        f.button(bx, py, pbw, 16, &label, WHITE, 0x000044, current == Some(p));
        spot(spots, bx, py, pbw, 16, Action::MasterFxPreset(p));
    }

    // ---- Module panels ----------------------------------------------------------
    let col_l = x + 14;
    let col_r = x + w - 14 - MFX_COL_W;
    let top = y + 66;
    let top_h = 18 + 3 * MFX_ROW_H + 4;
    let bot = top + top_h + 6;
    let bot_h = 18 + 6 * MFX_ROW_H + 4;
    let panels = [
        (FxModule::Filter, col_l, top, top_h),
        (FxModule::Crusher, col_r, top, top_h),
        (FxModule::Delay, col_l, bot, bot_h),
        (FxModule::Reverb, col_r, bot, bot_h),
    ];
    for (m, px, py, ph) in panels {
        draw_master_fx_panel(f, app, &fx, bpm, m, px, py, MFX_COL_W, ph, spots);
    }

    // ---- Info + footer ------------------------------------------------------------
    let iy = bot + bot_h + 8;
    let beat_ms = 60_000.0 / bpm.max(1) as f32;
    let delay_ms = crate::engine::master_fx::delay_seconds(&fx, bpm) * 1000.0;
    f.text_lim(
        x + 14,
        iy,
        &format!(
            "TEMPO {bpm} BPM: beat {beat_ms:.0} ms, delay {delay_ms:.0} ms   STATE {}",
            fx.active_summary()
        ),
        if fx.is_active() { LCYAN } else { 0x557799 },
        90,
    );
    f.text_lim(
        x + 14,
        iy + 12,
        "Live output, previews and F11 / pattern WAV exports all pass through the rack.",
        0x557799,
        90,
    );
    f.text_lim(
        x + 14,
        y + h - 22,
        "Up/Dn row  Lf/Rt adjust  Space on/off  F C D R modules  B bypass  1-6 preset",
        0x446688,
        78,
    );
    f.button(
        x + w - 88,
        y + h - 26,
        74,
        16,
        "CLOSE",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, x + w - 88, y + h - 26, 74, 16, Action::MasterFxClose);
}

#[allow(clippy::too_many_arguments)]
fn draw_master_fx_panel(
    f: &mut Frame,
    app: &App,
    fx: &MasterFxSettings,
    bpm: u32,
    m: FxModule,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    spots: &mut Vec<Hotspot>,
) {
    let on = fx.module_on(m);
    let lit = on && fx.enabled;
    let accent = fx_module_color(m);
    f.fill(x, y, w, h, PANEL_BG);
    f.rect(x, y, w, h, if lit { accent } else { PANEL_LINE });
    let head_bg = if lit {
        blend_rgb(0x000018, accent, 0.22)
    } else {
        0x000044
    };
    f.fill(x + 1, y + 1, w - 2, 15, head_bg);
    f.fill(x + 6, y + 6, 5, 5, if lit { accent } else { 0x202838 });
    f.text(x + 16, y + 4, m.label(), if lit { WHITE } else { LGRAY });
    let note = match m {
        FxModule::Filter => "resonant SVF",
        FxModule::Crusher => "bits + rate",
        FxModule::Delay => "tempo synced",
        FxModule::Reverb => "comb + allpass",
    };
    f.text(x + 16 + 8 * 9, y + 4, note, if lit { LGRAY } else { DGRAY });
    let bw = 46;
    let bx = x + w - bw - 3;
    f.button(
        bx,
        y + 2,
        bw,
        12,
        if on { "ON" } else { "OFF" },
        if on { LGREEN } else { DGRAY },
        0x000028,
        on,
    );
    spot(spots, bx, y + 2, bw, 12, Action::MasterFxToggleModule(m));

    let label_x = x + 6;
    let minus_x = x + 58;
    let bar_x = minus_x + 14;
    let value_chars = 11;
    let plus_x = x + w - 6 - value_chars * 8 - 4 - 12;
    let bar_w = plus_x - 2 - bar_x;
    let mut ry = y + 18;
    for &p in m.params() {
        let selected = app.master_fx_sel == p;
        let relevant = p.relevant(fx);
        if selected {
            f.fill(x + 2, ry - 1, w - 4, MFX_ROW_H - 2, 0x00205A);
        }
        spot(
            spots,
            x + 2,
            ry - 1,
            w - 4,
            MFX_ROW_H - 2,
            Action::MasterFxSelect(p),
        );
        let label_col = if selected {
            YELLOW
        } else if lit && relevant {
            LGRAY
        } else {
            DGRAY
        };
        f.text(label_x, ry + 2, p.label(), label_col);
        f.button(minus_x, ry, 12, 12, "-", LGRAY, 0x000028, false);
        spot(spots, minus_x, ry, 12, 12, Action::MasterFxAdjust(p, -1));
        f.fill(bar_x, ry, bar_w, 12, 0x050A18);
        let (lo, hi) = p.range();
        if p.is_discrete() {
            let count = (hi - lo + 1).max(1);
            let sw = bar_w / count;
            let cur = p.get(fx);
            for k in 0..count {
                let v = lo + k;
                let sx = bar_x + k * sw;
                let active = v == cur;
                let c = if active {
                    if lit {
                        accent
                    } else {
                        0x56607A
                    }
                } else {
                    0x101830
                };
                f.fill(sx + 1, ry + 2, sw - 2, 8, c);
                let label = match p {
                    FxParam::FilterMode => Some(["LP", "HP", "BP"][k as usize]),
                    FxParam::DelayPingPong => Some(["OFF", "ON"][k as usize]),
                    _ => None,
                };
                if let Some(t) = label {
                    let tw = t.len() as i32 * 8;
                    f.text(
                        sx + (sw - tw) / 2,
                        ry + 2,
                        t,
                        if active { BLACK } else { DGRAY },
                    );
                }
                spot(spots, sx, ry, sw, 12, Action::MasterFxSet(p, v));
            }
        } else {
            let segs = 20;
            let sw = bar_w / segs;
            let frac = p.fraction(fx);
            let lit_segs = (frac * segs as f32).round() as i32;
            for k in 0..segs {
                let on_seg = k < lit_segs.max(if frac > 0.0 { 1 } else { 0 });
                let c = if on_seg {
                    if lit && relevant {
                        blend_rgb(
                            blend_rgb(accent, 0x203060, 0.45),
                            accent,
                            k as f32 / segs as f32,
                        )
                    } else {
                        0x3A4458
                    }
                } else {
                    0x101830
                };
                f.fill(bar_x + k * sw + 1, ry + 3, sw - 2, 6, c);
                spot(
                    spots,
                    bar_x + k * sw,
                    ry,
                    sw,
                    12,
                    Action::MasterFxSet(p, p.value_for_segment(k as usize, segs as usize)),
                );
            }
        }
        f.button(plus_x, ry, 12, 12, "+", LGRAY, 0x000028, false);
        spot(spots, plus_x, ry, 12, 12, Action::MasterFxAdjust(p, 1));
        f.text_lim(
            plus_x + 16,
            ry + 2,
            &p.display(fx, bpm),
            if lit && relevant { YELLOW } else { DGRAY },
            value_chars as usize,
        );
        ry += MFX_ROW_H;
    }
    if m == FxModule::Reverb {
        // Spare rows in the reverb panel: show the estimated decay time.
        let decay = crate::engine::master_fx::reverb_decay_seconds(fx);
        let fy = y + h - 4 - MFX_ROW_H - 2;
        f.hline(x + 6, fy - 4, w - 12, PANEL_LINE_DIM);
        f.text(
            label_x,
            fy,
            &format!("DECAY ~{decay:.1} s   PRE-DELAY {} ms", fx.reverb_predelay),
            if lit { LCYAN } else { DGRAY },
        );
    }
}

fn draw_audio_monitor_modal(f: &mut Frame, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let w = 600;
    let h = 300;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    modal_frame(f, spots, x, y, w, h, "AUDIO MONITOR & LIMITER");

    // ---- Monitor --------------------------------------------------------
    f.text(x + 14, y + 24, "MONITOR", LBLUE);
    f.hline(x + 76, y + 28, w - 90, PANEL_LINE_DIM);

    let dsp = eng.dsp_load;
    f.text(x + 14, y + 38, "DSP LOAD", DGRAY);
    draw_audio_bar(f, x + 110, y + 38, 220, 10, dsp.min(1.0));
    let dsp_pct = (dsp * 100.0).min(999.0).round() as u32;
    let dsp_col = if dsp >= 0.85 {
        LRED
    } else if dsp >= 0.60 {
        YELLOW
    } else {
        LGREEN
    };
    f.text(x + 340, y + 39, &format!("{dsp_pct:>5}%"), dsp_col);
    f.text(x + 406, y + 39, "engine / buffer", 0x557799);

    let peak_db = eng.meter_peak_db();
    f.text(x + 14, y + 56, "PEAK dBFS", DGRAY);
    // Map -48..0 dBFS onto the meter width so quiet signals stay visible.
    let peak_frac = ((peak_db + 48.0) / 48.0).clamp(0.0, 1.0);
    draw_audio_bar(f, x + 110, y + 56, 220, 10, peak_frac);
    let peak_txt = if peak_db <= -99.0 {
        "  -inf".to_string()
    } else {
        format!("{peak_db:>6.1}")
    };
    f.text(
        x + 340,
        y + 57,
        &format!("{peak_txt} dBFS"),
        audio_peak_color(eng, peak_db),
    );
    f.text(x + 444, y + 57, "pre-limiter, held", 0x557799);

    // ---- Protection & counters -----------------------------------------
    f.text(x + 14, y + 80, "PROTECTION & COUNTERS", LBLUE);
    f.hline(x + 182, y + 84, w - 196, PANEL_LINE_DIM);

    let lim_on = eng.limiter_enabled();
    let reduction = eng.limiter_reduction_db();
    f.text(x + 14, y + 94, "LIMITER", DGRAY);
    f.text(
        x + 110,
        y + 94,
        if lim_on { "ON" } else { "OFF" },
        if lim_on { LGREEN } else { LRED },
    );
    f.text(x + 190, y + 94, "CEILING", DGRAY);
    f.text(
        x + 270,
        y + 94,
        &format!("{:.1} dBFS", eng.limiter_ceiling_db()),
        LGRAY,
    );
    f.text(x + 370, y + 94, "REDUCTION", DGRAY);
    f.text(
        x + 462,
        y + 94,
        &format!("{:.1} dB", reduction),
        if reduction >= 0.05 { YELLOW } else { DGRAY },
    );

    let lim_hits = eng.limiter_hits_display();
    let hard_clips = eng.hard_clip_frames_display();
    f.text(x + 14, y + 112, "LIMITER HITS", DGRAY);
    f.text_lim(
        x + 118,
        y + 112,
        &format!("{lim_hits} frames"),
        if lim_hits > 0 { YELLOW } else { LGRAY },
        26,
    );
    f.text(x + 344, y + 112, "HARD CLIPS", DGRAY);
    f.text_lim(
        x + 432,
        y + 112,
        &format!("{hard_clips} frames"),
        if hard_clips > 0 { LRED } else { LGRAY },
        19,
    );

    // ---- Settings -------------------------------------------------------
    f.text(x + 14, y + 130, "SETTINGS", LBLUE);
    f.hline(x + 84, y + 134, w - 98, PANEL_LINE_DIM);

    f.text(x + 14, y + 148, "LIMITER", DGRAY);
    f.button(
        x + 100,
        y + 144,
        54,
        16,
        if lim_on { "ON" } else { "OFF" },
        if lim_on { LGREEN } else { LRED },
        0x000044,
        lim_on,
    );
    spot(spots, x + 100, y + 144, 54, 16, Action::AudioToggleLimiter);
    f.text(
        x + 168,
        y + 148,
        "Transparent lookahead peak limiter",
        0x557799,
    );

    f.text(x + 14, y + 174, "CEILING", DGRAY);
    let labels = ["-0.2 dB", "-1 dB", "-3 dB", "-6 dB"];
    let active_preset = eng.limiter_ceiling_preset();
    for (i, label) in labels.iter().enumerate() {
        let bx = x + 100 + i as i32 * 82;
        f.button(
            bx,
            y + 170,
            78,
            16,
            label,
            WHITE,
            0x000044,
            i == active_preset,
        );
        spot(spots, bx, y + 170, 78, 16, Action::AudioSetCeiling(i));
    }
    f.text(x + 444, y + 174, "more headroom ->", 0x557799);

    f.text(
        x + 14,
        y + 200,
        &format!("MASTER {}%", eng.master_volume),
        if eng.master_volume > 100 {
            YELLOW
        } else {
            LGRAY
        },
    );
    f.button(x + 118, y + 196, 82, 16, "MSTR -5%", WHITE, 0x000044, false);
    spot(spots, x + 118, y + 196, 82, 16, Action::AudioLowerMaster);
    f.button(
        x + 208,
        y + 196,
        124,
        16,
        "RESET COUNTERS",
        WHITE,
        0x000044,
        false,
    );
    spot(spots, x + 208, y + 196, 124, 16, Action::AudioResetCounters);
    f.text(x + 342, y + 200, "explicit - no auto-gain", 0x557799);

    // ---- Advice + notes -------------------------------------------------
    let (warning, warn_col) = if eng.hard_clip_frames > 0 {
        (
            "HARD CLIPPING DETECTED - turn limiter ON or lower MSTR.",
            LRED,
        )
    } else if dsp >= 0.85 {
        (
            "HIGH DSP LOAD - audio may crackle; close apps or try --scale 1.",
            YELLOW,
        )
    } else if !lim_on {
        (
            "Limiter bypassed - output is hard-clamped at 0 dBFS.",
            YELLOW,
        )
    } else if eng.limiter_hits > 0 {
        (
            "Limiter is catching peaks - lower MSTR for more dynamics.",
            YELLOW,
        )
    } else {
        ("Headroom looks healthy - no clipping detected.", LGREEN)
    };
    f.text_lim(x + 14, y + 224, warning, warn_col, 71);

    f.text_lim(
        x + 14,
        y + 244,
        "DSP: engine render / buffer. PEAK: held pre-limiter, 8x/s refresh.",
        0x557799,
        71,
    );
    f.text_lim(
        x + 14,
        y + 254,
        "L: limiter-limited frames. C: hard-clipped frames when limiter is OFF.",
        0x557799,
        71,
    );

    f.text(
        x + 14,
        y + 276,
        "L toggle  Left/Right ceiling  M mstr -5%  R reset",
        0x446688,
    );
    f.button(
        x + w - 88,
        y + h - 26,
        74,
        16,
        "CLOSE",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, x + w - 88, y + h - 26, 74, 16, Action::AudioClose);
}

fn draw_song_info_modal(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    let w = 600;
    let h = 214;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    modal_frame(f, spots, x, y, w, h, "SONG INFO");

    let label_x = x + 12;
    let val_x = x + 132;
    let val_chars = ((w - 144) / 8) as usize;
    let mut ly = y + 24;

    macro_rules! row {
        ($label:expr, $value:expr, $col:expr $(,)?) => {{
            f.text(label_x, ly, $label, DGRAY);
            f.text_lim(val_x, ly, $value, $col, val_chars);
            ly += 12;
        }};
    }

    let name = if module.name.is_empty() {
        "(untitled)".to_string()
    } else {
        module.name.clone()
    };
    row!("Name", &name, LCYAN);
    let tracker = if module.tracker.is_empty() {
        "(unspecified)"
    } else {
        module.tracker.as_str()
    };
    row!("Author/Tracker", tracker, WHITE);

    let format = source_format_label(module);
    row!("Format", format, LGRAY);
    if let Some(path) = &module.path {
        row!("Source", &path.display().to_string(), LCYAN);
        let size = std::fs::metadata(path)
            .map(|m| m.len())
            .map(|b| format!("{} bytes", b))
            .unwrap_or_else(|_| "(unavailable)".into());
        let state = if module.modified {
            "modified (unsaved changes)"
        } else {
            "saved"
        };
        row!("File", &format!("{}   -   {}", size, state), LGRAY);
    } else {
        row!("Source", "(not saved yet)", DGRAY);
        row!(
            "File",
            if module.modified {
                "unsaved changes"
            } else {
                "new module"
            },
            LGRAY,
        );
    }
    f.hline(label_x, ly + 2, w - 24, PANEL_LINE_DIM);
    ly += 10;

    let engine_col = if module.linear() { LCYAN } else { LGREEN };
    row!(
        "Engine",
        if module.linear() {
            "XM linear periods (XM-LIN)"
        } else {
            "ProTracker Amiga periods (PT-AMI)"
        },
        engine_col,
    );
    row!(
        "Timing",
        &format!(
            "{} channels  -  {} ticks/row  -  {} BPM",
            module.channels, module.speed, module.bpm
        ),
        LGRAY,
    );
    let mut used_pats: Vec<usize> = Vec::new();
    for &o in &module.orders {
        let p = o as usize;
        if p < module.patterns.len() && !used_pats.contains(&p) {
            used_pats.push(p);
        }
    }
    row!(
        "Structure",
        &format!(
            "{} patterns ({} used)  -  {} orders  -  restart {:02X}",
            module.patterns.len(),
            used_pats.len(),
            module.orders.len(),
            module.restart_pos
        ),
        LGRAY,
    );
    let used_inst = module
        .highest_instrument_index()
        .map(|i| i + 1)
        .unwrap_or(0);
    let total_samples: usize = module.instruments.iter().map(|i| i.samples.len()).sum();
    row!(
        "Content",
        &format!(
            "{} instruments used  -  {} samples  -  {} arranger overrides",
            used_inst,
            total_samples,
            module.arranger_override_count()
        ),
        LGRAY,
    );
    let secs = module.rough_duration_secs();
    let tenths = (secs * 10.0).round() as u32;
    let duration = format!("{}:{:04.1}", tenths / 600, (tenths % 600) as f32 / 10.0);
    row!(
        "Length",
        &format!("~{} (estimated at initial tempo)", duration),
        LGRAY,
    );
    f.text_lim(
        label_x,
        ly + 4,
        "XM/MOD store a 20-char name + tracker/author field. Projects keep both.",
        0x557799,
        val_chars + 14,
    );

    let by = y + h - 30;
    let buttons: [(&str, i32, i32, Action); 3] = [
        ("Rename Name", x + 12, 104, Action::SongInfoName),
        ("Edit Author", x + 120, 100, Action::SongInfoTracker),
        ("Close", x + w - 76, 64, Action::SongInfoClose),
    ];
    for (label, bx, bw, action) in buttons {
        f.button(bx, by, bw, 16, label, WHITE, 0x000066, false);
        spot(spots, bx, by, bw, 16, action);
    }
    let _ = app;
}

fn draw_lane_picker_modal(
    f: &mut Frame,
    eng: &Engine,
    state: &LanePickerState,
    spots: &mut Vec<Hotspot>,
) {
    let module = &eng.module;
    let w = 480;
    let h = 300;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    let title = format!(
        "LANE SOURCE   SLOT {:02X}   CH {:02X}",
        state.slot,
        state.ch + 1
    );
    modal_frame(f, spots, x, y, w, h, &title);
    let primary = module.pattern_for_order(state.slot);
    let cur_lane = module.lane_ref(state.slot, state.ch);
    let cur_txt = match cur_lane {
        LaneRef::Primary => format!("PRIMARY (P{:02X})", primary),
        LaneRef::Off => "OFF".to_string(),
        LaneRef::Pattern(p) => format!("P{:02X}", p),
    };
    f.text_lim(
        x + 10,
        y + 22,
        &format!("Current: {}   -   pick a source", cur_txt),
        LGRAY,
        56,
    );
    let total = 2 + module.patterns.len();
    let visible = LANE_PICKER_VISIBLE;
    let scroll = visible_scroll_offset(state.scroll, state.selected, total, visible);
    let lx = x + 10;
    let ly = y + 36;
    let lw = w - 20;
    f.fill(lx, ly, lw, visible as i32 * LANE_PICKER_ROW_H, 0x000008);
    f.rect(
        lx,
        ly,
        lw,
        visible as i32 * LANE_PICKER_ROW_H,
        PANEL_LINE_DIM,
    );
    for i in 0..visible {
        let idx = scroll + i;
        if idx >= total {
            break;
        }
        let ry = ly + 1 + i as i32 * LANE_PICKER_ROW_H;
        let selected = idx == state.selected;
        let bg = if selected { CURSOR_BG } else { 0x000008 };
        f.fill(lx + 1, ry, lw - 14, LANE_PICKER_ROW_H - 1, bg);
        let (text, col) = match idx {
            0 => (
                format!("PRIMARY   use this slot's main pattern (P{:02X})", primary),
                if selected { YELLOW } else { LCYAN },
            ),
            1 => (
                "OFF       silence this channel in this slot".to_string(),
                if selected { YELLOW } else { LRED },
            ),
            n => {
                let pidx = n - 2;
                let (rows, events) = module
                    .pattern_at(pidx)
                    .map(|p| (p.rows, p.cells.iter().filter(|c| !c.is_empty()).count()))
                    .unwrap_or((0, 0));
                (
                    format!("P{:02X}       {:3} rows   {:4} events", pidx, rows, events),
                    if selected {
                        YELLOW
                    } else {
                        pattern_color(pidx)
                    },
                )
            }
        };
        f.text_lim(lx + 5, ry + 4, &text, col, 54);
        spot(
            spots,
            lx,
            ry,
            lw - 12,
            LANE_PICKER_ROW_H,
            Action::LanePickChoose(idx),
        );
    }
    f.scrollbar_v(
        LANE_PICKER_SCROLL_X,
        LANE_PICKER_SCROLL_Y,
        LANE_PICKER_SCROLL_W,
        LANE_PICKER_SCROLL_H,
        total,
        visible,
        scroll,
    );
    f.text(
        x + 10,
        y + h - 22,
        "Enter choose   Up/Down move   Esc cancel",
        0x6688AA,
    );
    f.button(
        x + w - 92,
        y + h - 28,
        80,
        16,
        "CANCEL",
        WHITE,
        0x000066,
        false,
    );
    spot(
        spots,
        x + w - 92,
        y + h - 28,
        80,
        16,
        Action::LanePickCancel,
    );
}

fn draw_wav_export_modal(f: &mut Frame, app: &App, spots: &mut Vec<Hotspot>) {
    let w = 580;
    let h = 156;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    modal_frame(f, spots, x, y, w, h, "EXPORTING WAV");
    let Some(job) = app.wav_export.as_ref() else {
        return;
    };
    let snap = job.snapshot();
    let fname = snap
        .path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| snap.path.display().to_string());
    f.text(x + 12, y + 22, "File", DGRAY);
    f.text_lim(x + 52, y + 22, &fname, LCYAN, ((w - 64) / 8) as usize);

    let status = if snap.cancelling {
        "Cancelling..."
    } else if snap.extended {
        "Rendering extended/looped song..."
    } else {
        "Rendering offline mixdown at 44.1 kHz..."
    };
    f.text(
        x + 12,
        y + 36,
        status,
        if snap.cancelling { YELLOW } else { LGRAY },
    );

    // Segmented retro progress bar.
    let bx = x + 12;
    let by = y + 52;
    let bw = w - 24;
    let bh = 18;
    f.fill(bx, by, bw, bh, 0x000810);
    f.rect(bx, by, bw, bh, LBLUE);
    let segments = 36usize;
    let inner_w = (bw - 4).max(1);
    let progress = snap.progress.clamp(0.0, 1.0);
    let filled = (progress * segments as f32).round() as usize;
    for i in 0..segments {
        let sx0 = bx + 2 + (i as i32 * inner_w) / segments as i32;
        let sx1 = bx + 2 + ((i as i32 + 1) * inner_w) / segments as i32;
        let sw = (sx1 - sx0 - 1).max(1);
        let col = if i < filled {
            if snap.cancelling {
                YELLOW
            } else if i * 5 >= segments * 4 {
                LGREEN
            } else {
                LCYAN
            }
        } else {
            0x0A1624
        };
        f.fill(sx0, by + 2, sw, bh - 4, col);
    }

    let pct = (progress * 100.0).round() as i32;
    let detail = if snap.extended {
        format!(
            "{:3}%   {:.1} s rendered - extended render (cap {:.0} s)",
            pct,
            snap.done_seconds,
            wavexport_max_seconds()
        )
    } else {
        format!(
            "{:3}%   {:.1} s / ~{:.1} s estimated",
            pct,
            snap.done_seconds,
            snap.est_seconds.max(0.05)
        )
    };
    f.text_lim(x + 12, y + 76, &detail, LCYAN, ((w - 24) / 8) as usize);
    f.text_lim(
        x + 12,
        y + 91,
        "Background render: the interface stays responsive while rendering.",
        0x6688AA,
        ((w - 24) / 8) as usize,
    );
    f.text_lim(
        x + 12,
        y + 103,
        "Cancel is safe: an existing output file is left untouched.",
        0x6688AA,
        ((w - 24) / 8) as usize,
    );

    let bw2 = 128;
    let bx2 = x + w - bw2 - 12;
    let by2 = y + h - 30;
    let label = if snap.cancelling {
        "CANCELLING..."
    } else {
        "CANCEL EXPORT"
    };
    f.button(bx2, by2, bw2, 18, label, WHITE, 0x000066, snap.cancelling);
    spot(spots, bx2, by2, bw2, 18, Action::WavExportCancel);
}

fn wavexport_max_seconds() -> f64 {
    crate::wavexport::EXPORT_MAX_SECONDS
}

fn draw_pattern_tools_modal(
    f: &mut Frame,
    app: &App,
    state: &pattern_tools::PatternToolsState,
    spots: &mut Vec<Hotspot>,
) {
    let w = 620;
    let h = 340;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    let title = match app.pattern_sel {
        Some(sel) => {
            let (r0, r1, c0, c1) = sel.bounds();
            format!(
                "PATTERN TOOLS   SELECTION {} ROWS x {} CH",
                r1 - r0 + 1,
                c1 - c0 + 1
            )
        }
        None => "PATTERN TOOLS   NO SELECTION".into(),
    };
    modal_frame(f, spots, x, y, w, h, &title);

    // Tool list.
    let tools = pattern_tools::TOOLS;
    let lx = x + 10;
    let ly = y + 24;
    let lw = 200;
    let row_h = 24;
    f.fill(lx, ly, lw, tools.len() as i32 * row_h, 0x000008);
    f.rect(lx, ly, lw, tools.len() as i32 * row_h, PANEL_LINE);
    for (idx, def) in tools.iter().enumerate() {
        let ry = ly + idx as i32 * row_h;
        let selected = idx == state.tool_index;
        f.fill(
            lx + 1,
            ry,
            lw - 2,
            row_h - 1,
            if selected {
                CURSOR_BG
            } else if idx % 2 == 0 {
                0x000C1C
            } else {
                PANEL_BG
            },
        );
        f.rect(
            lx + 1,
            ry,
            lw - 2,
            row_h - 1,
            if selected { YELLOW } else { PANEL_LINE_DIM },
        );
        f.text(
            lx + 8,
            ry + 8,
            &format!("{} {}", idx + 1, def.name),
            if selected { YELLOW } else { WHITE },
        );
        spot(
            spots,
            lx + 1,
            ry,
            lw - 2,
            row_h - 1,
            Action::PatternToolSelect(idx),
        );
    }

    // Detail panel.
    let rx = x + 220;
    let ry = y + 24;
    let rw = w - 230;
    let rh = 250;
    f.fill(rx, ry, rw, rh, PANEL_BG);
    f.rect(rx, ry, rw, rh, PANEL_LINE);
    let def = state.tool();
    f.text(rx + 10, ry + 8, def.name, YELLOW);
    for (i, line) in wrap_text(def.desc, 44).iter().take(3).enumerate() {
        f.text(rx + 10, ry + 22 + i as i32 * 10, line, LGRAY);
    }
    let sel_line = match app.pattern_sel {
        Some(sel) => {
            let (r0, r1, c0, c1) = sel.bounds();
            format!(
                "Selection rows {:02X}-{:02X}, ch {:02X}-{:02X}",
                r0,
                r1,
                c0 + 1,
                c1 + 1
            )
        }
        None => "No block selection - Esc, then Shift+Arrows".into(),
    };
    f.text_lim(
        rx + 10,
        ry + 58,
        &sel_line,
        if app.pattern_sel.is_some() {
            LCYAN
        } else {
            LRED
        },
        44,
    );

    let mut cy = ry + 80;
    if def.controls.is_empty() {
        f.text(
            rx + 10,
            cy,
            "No parameters - Enter applies to the selection.",
            0x6688AA,
        );
    }
    for (ci, ctrl) in def.controls.iter().enumerate() {
        let active = ci == state.active_control;
        let prefix = if active { "> " } else { "  " };
        f.text_lim(
            rx + 10,
            cy,
            &format!("{}{}", prefix, ctrl.label),
            if active { YELLOW } else { LBLUE },
            20,
        );
        let val_txt =
            pattern_tools::PatternToolsState::format_param(ctrl.param, state.get_param(ctrl.param));
        let minus_x = rx + rw - 130;
        let val_x = rx + rw - 114;
        let plus_x = rx + rw - 52;
        f.button(minus_x, cy - 3, 14, 14, "-", WHITE, 0x000066, false);
        spot(
            spots,
            minus_x,
            cy - 3,
            14,
            14,
            Action::PatternToolStep(ctrl.param.index(), -1),
        );
        f.fill(val_x, cy - 3, 56, 14, BLACK);
        f.rect(
            val_x,
            cy - 3,
            56,
            14,
            if active { YELLOW } else { PANEL_LINE_DIM },
        );
        let vx = val_x + (56 - val_txt.chars().count() as i32 * 8) / 2;
        f.text(vx, cy, &val_txt, if active { YELLOW } else { WHITE });
        f.button(plus_x, cy - 3, 14, 14, "+", WHITE, 0x000066, false);
        spot(
            spots,
            plus_x,
            cy - 3,
            14,
            14,
            Action::PatternToolStep(ctrl.param.index(), 1),
        );
        cy += 24;
    }
    if !state.message.is_empty() {
        f.text_lim(rx + 10, ry + rh - 34, &state.message, LRED, 44);
    }
    f.text_lim(
        rx + 10,
        ry + rh - 18,
        "All pattern tools need a block selection.",
        0x557799,
        44,
    );

    // Footer.
    let by = y + h - 32;
    f.button(x + 12, by, 140, 18, "APPLY [Enter]", WHITE, 0x000066, true);
    spot(spots, x + 12, by, 140, 18, Action::PatternToolApply);
    f.button(
        x + w - 112,
        by,
        100,
        18,
        "CLOSE [Esc]",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, x + w - 112, by, 100, 18, Action::PatternToolCancel);
    f.text(
        x + 12,
        y + h - 12,
        "Up/Down tool  Tab control  Left/Right adjust  Enter apply  Esc close",
        0x88AACC,
    );
}

fn sound_model_color(model: synth::SoundModel) -> u32 {
    match model {
        synth::SoundModel::Synth => LCYAN,
        synth::SoundModel::Drum => YELLOW,
        synth::SoundModel::Fx => LMAGENTA,
        synth::SoundModel::Chip => LGREEN,
    }
}

fn draw_sound_lab_modal(
    f: &mut Frame,
    app: &App,
    eng: &Engine,
    state: &super::sound_lab::SoundLabState,
    spots: &mut Vec<Hotspot>,
) {
    let w = 760;
    let h = 400;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    let ins_num = app.current_instrument_number();
    let ins = eng.module.instruments.get((ins_num - 1) as usize);
    let title = format!(
        "SOUND LAB   {}   PRESET {:02}/{:02}   TARGET I{:02X} S{}",
        state.model().label(),
        state.preset_index + 1,
        synth::preset_count(),
        ins_num,
        app.selected_sample + 1
    );
    modal_frame(f, spots, x, y, w, h, &title);

    // Category tabs (SYNTH / DRUM / FX / CHIP) above the preset list.
    let lx = x + 10;
    let lw = 190;
    let tab_w = (lw - 6) / 4;
    for (ti, model) in synth::SoundModel::ALL.iter().enumerate() {
        let tx = lx + ti as i32 * (tab_w + 2);
        let active = *model == state.model();
        let col = sound_model_color(*model);
        f.fill(
            tx,
            y + 24,
            tab_w,
            16,
            if active { CURSOR_BG } else { 0x000008 },
        );
        f.rect(
            tx,
            y + 24,
            tab_w,
            16,
            if active { YELLOW } else { PANEL_LINE_DIM },
        );
        let label = model.label();
        let lw_px = label.len() as i32 * 8;
        f.text(
            tx + (tab_w - lw_px) / 2,
            y + 28,
            label,
            if active { YELLOW } else { col },
        );
        spot(spots, tx, y + 24, tab_w, 16, Action::SoundLabCategory(ti));
    }

    // Preset list: the presets of the current category.
    let ly = y + 44;
    let list_h = (y + h - 38) - ly;
    let indices: Vec<usize> = (0..synth::preset_count())
        .filter(|&i| synth::preset_info(i).model == state.model())
        .collect();
    let count = indices.len().max(1);
    let row_h = (list_h / count as i32).clamp(12, 19);
    f.fill(lx, ly, lw, count as i32 * row_h, 0x000008);
    f.rect(lx, ly, lw, count as i32 * row_h, PANEL_LINE);
    for (row, &i) in indices.iter().enumerate() {
        let info = synth::preset_info(i);
        let ry = ly + row as i32 * row_h;
        let selected = i == state.preset_index;
        let model_col = sound_model_color(info.model);
        f.fill(
            lx + 1,
            ry,
            lw - 2,
            row_h - 1,
            if selected {
                CURSOR_BG
            } else if row % 2 == 0 {
                0x000C1C
            } else {
                PANEL_BG
            },
        );
        f.rect(
            lx + 1,
            ry,
            lw - 2,
            row_h - 1,
            if selected { YELLOW } else { PANEL_LINE_DIM },
        );
        f.text_lim(
            lx + 6,
            ry + (row_h - 9) / 2,
            &format!("{:02} {}", i + 1, info.name),
            if selected { YELLOW } else { model_col },
            23,
        );
        spot(
            spots,
            lx + 1,
            ry,
            lw - 2,
            row_h - 1,
            Action::SoundLabSelectPreset(i),
        );
    }

    // Right panel.
    let rx = x + 210;
    let ry = y + 24;
    let rw = w - 220;
    let rh = 320;
    f.fill(rx, ry, rw, rh, PANEL_BG);
    f.rect(rx, ry, rw, rh, PANEL_LINE);
    let model_col = sound_model_color(state.model());
    let chip = state.model() == synth::SoundModel::Chip;
    f.text(rx + 10, ry + 6, state.preset_name(), YELLOW);
    let badge = if chip {
        chipsynth::chip_name(state.params.chip.chip)
    } else {
        state.model().label()
    };
    f.text_lim(
        rx + rw - 10 - badge.len() as i32 * 8,
        ry + 6,
        badge,
        model_col,
        10,
    );

    // Waveform preview (generated from current parameters).
    let preview = synth::generate_sound(&state.params, state.preset_name());
    let looped = preview.loop_type != LoopType::None;
    let loop_range = looped.then(|| {
        let ls = preview.loop_start as usize;
        (ls, ls + preview.loop_length as usize)
    });
    let wx = rx + 10;
    let wy = ry + 20;
    let ww = rw - 20;
    let wh = 68;
    // CHIP shows the whole sample plus a zoom on two waveform cycles so the
    // 4-bit steps and duty cycles are visible.
    let zoom_w = if chip { 150 } else { 0 };
    let main_w = if chip { ww - zoom_w - 6 } else { ww };
    f.fill(wx, wy, main_w, wh, SCOPE_BG);
    f.rect(wx, wy, main_w, wh, PANEL_LINE);
    draw_waveform_view(
        f,
        wx + 1,
        wy + 1,
        main_w - 2,
        wh - 2,
        &preview.data,
        if chip { loop_range } else { None },
        LCYAN,
        true,
    );
    let loop_txt = if !looped {
        "ONE-SHOT".to_string()
    } else if chip {
        let (ls, le) = loop_range.unwrap_or((0, 0));
        format!("LOOP {}-{}", ls, le)
    } else {
        "LOOP".to_string()
    };
    let info_txt = format!("{} FR  {}", preview.data.len(), loop_txt);
    if chip {
        // Dense chip loops fill the view: keep the label readable.
        f.text_lim_bg(wx + 5, wy + 4, &info_txt, 0x88AACC, SCOPE_BG, 40);
    } else {
        f.text(wx + 5, wy + 4, &info_txt, 0x6688AA);
    }
    if chip {
        let zx = wx + main_w + 6;
        f.fill(zx, wy, zoom_w, wh, SCOPE_BG);
        f.rect(zx, wy, zoom_w, wh, PANEL_LINE);
        let span = chipsynth::BASE_PERIOD * 2;
        let len = preview.data.len();
        let start = match loop_range {
            Some((ls, _)) => ls,
            None => (len / 8).min(len.saturating_sub(span)),
        };
        let end = (start + span).min(len);
        if end > start {
            let zoom: Vec<f32> = (start..start + span)
                .map(|i| {
                    // Wrap through the loop so short loops still fill the view.
                    let i = match loop_range {
                        Some((ls, le)) if i >= le && le > ls => ls + (i - ls) % (le - ls),
                        _ => i.min(len - 1),
                    };
                    preview.data[i]
                })
                .collect();
            draw_waveform_view(
                f,
                zx + 1,
                wy + 1,
                zoom_w - 2,
                wh - 2,
                &zoom,
                None,
                LGREEN,
                true,
            );
        }
        f.text_lim_bg(zx + 5, wy + 4, "2 CYCLES", 0x88AACC, SCOPE_BG, 10);
    }
    let sample_count = ins.map(|i| i.samples.len()).unwrap_or(0);
    let ins_display = ins
        .map(|i| i.name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("unnamed");
    let selected_name = ins
        .and_then(|i| i.samples.get(app.selected_sample))
        .map(|s| s.name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("unnamed");
    let replace_txt = if app.selected_sample < sample_count {
        format!("Repl: S{:02X} \"{}\"", app.selected_sample, selected_name)
    } else {
        format!("Repl: none (S{:02X} missing)", app.selected_sample)
    };
    f.text_lim(
        rx + 10,
        ry + 94,
        &format!(
            "Add: S{:02X} I{:02X} \"{}\" ({}/16)   {}",
            sample_count, ins_num, ins_display, sample_count, replace_txt
        ),
        LGRAY,
        66,
    );

    // Parameter controls. CHIP groups its parameters into pages; Tab walks
    // through every control and flips pages as it goes.
    let controls = state.controls();
    let mut cy = ry + 112;
    let active_page = state.active_page();
    if chip {
        let pages = state.pages();
        let mut tx = rx + 10;
        for &page in &pages {
            let label = synth::CHIP_PAGES[page];
            let tw = label.len() as i32 * 8 + 16;
            let active = page == active_page;
            f.fill(
                tx,
                cy - 4,
                tw,
                15,
                if active { CURSOR_BG } else { 0x000008 },
            );
            f.rect(
                tx,
                cy - 4,
                tw,
                15,
                if active { YELLOW } else { PANEL_LINE_DIM },
            );
            f.text(tx + 8, cy, label, if active { YELLOW } else { LGREEN });
            spot(spots, tx, cy - 4, tw, 15, Action::SoundLabPage(page));
            tx += tw + 4;
        }
        f.text(tx + 6, cy, "Tab: next field", 0x6688AA);
        cy += 22;
    }
    for (ci, ctrl) in controls.iter().enumerate() {
        if chip && synth::chip_page(ctrl.param) != active_page {
            continue;
        }
        let active = ci == state.active_control;
        let prefix = if active { "> " } else { "  " };
        f.text_lim(
            rx + 10,
            cy,
            &format!("{}{}", prefix, ctrl.label),
            if active { YELLOW } else { LBLUE },
            24,
        );
        let val_txt = state.params.format_param(ctrl.param);
        let plus_x = rx + rw - 26;
        let val_x = plus_x - 2 - 92;
        let minus_x = val_x - 2 - 14;
        f.button(minus_x, cy - 3, 14, 14, "-", WHITE, 0x000066, false);
        spot(
            spots,
            minus_x,
            cy - 3,
            14,
            14,
            Action::SoundLabStep(ctrl.param.index(), -1),
        );
        f.fill(val_x, cy - 3, 92, 14, BLACK);
        f.rect(
            val_x,
            cy - 3,
            92,
            14,
            if active { YELLOW } else { PANEL_LINE_DIM },
        );
        let vw = val_txt.chars().count() as i32 * 8;
        f.text(
            val_x + ((92 - vw) / 2).max(2),
            cy,
            &val_txt,
            if active { YELLOW } else { WHITE },
        );
        f.button(plus_x, cy - 3, 14, 14, "+", WHITE, 0x000066, false);
        spot(
            spots,
            plus_x,
            cy - 3,
            14,
            14,
            Action::SoundLabStep(ctrl.param.index(), 1),
        );
        cy += 18;
    }
    if chip {
        // How the sample is tuned: C-4 plays the 33452 Hz render (REL +24).
        f.text_lim(
            rx + 10,
            ry + rh - 30,
            &format!(
                "C-4 = {} Hz  REL {:+}  FT {:+}  {}",
                chipsynth::CHIP_SR as u32,
                preview.rel_note,
                preview.finetune,
                if looped {
                    "seamless sustain loop"
                } else {
                    "one-shot"
                }
            ),
            0x6688AA,
            64,
        );
    }
    if !state.message.is_empty() {
        f.text_lim(rx + 10, ry + rh - 14, &state.message, LRED, 64);
    }

    // Footer buttons.
    let by = y + h - 32;
    f.button(
        x + 12,
        by,
        124,
        18,
        "PREVIEW [Space]",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, x + 12, by, 124, 18, Action::SoundLabPreview);
    let add_label = format!("ADD TO I{:02X} [Enter]", ins_num);
    f.button(x + 140, by, 154, 18, &add_label, WHITE, 0x000066, true);
    spot(spots, x + 140, by, 154, 18, Action::SoundLabAdd);
    let replace_label = if app.selected_sample < sample_count {
        format!("REPLACE S{:02X} [Shift+Enter]", app.selected_sample)
    } else {
        "REPLACE [Shift+Enter]".to_string()
    };
    f.button(x + 298, by, 204, 18, &replace_label, WHITE, 0x000066, false);
    spot(spots, x + 298, by, 204, 18, Action::SoundLabReplace);
    f.button(x + 506, by, 86, 18, "RESEED [R]", WHITE, 0x000066, false);
    spot(spots, x + 506, by, 86, 18, Action::SoundLabReseed);
    f.button(
        x + w - 104,
        by,
        92,
        18,
        "CLOSE [Esc]",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, x + w - 104, by, 92, 18, Action::SoundLabCancel);
    f.text(
        x + 12,
        y + h - 12,
        "Up/Dn preset PgUp/Dn type Tab field L/R adjust Enter=ADD Shift+Enter=REPLACE Space=play",
        0x88AACC,
    );
}

fn draw_fx_assist_modal(f: &mut Frame, state: &fx_assist::FxAssistState, spots: &mut Vec<Hotspot>) {
    let defs = fx_assist::defs();
    let def = state.def();
    let (mx, my) = fx_assist::modal_origin();
    let w = fx_assist::MODAL_W;
    let h = fx_assist::MODAL_H;
    let title = format!(
        "FX ASSIST   PATTERN {:02X}   ROW {:02X}   CH {:02X}",
        state.target_pat,
        state.target_row,
        state.target_ch + 1
    );
    modal_frame(f, spots, mx, my, w, h, &title);

    // ---- Effect catalog (2 columns x 19 rows) ---------------------------
    f.fill(mx + 8, my + 22, 348, 356, PANEL_BG);
    f.rect(mx + 8, my + 22, 348, 356, PANEL_LINE);
    f.text(mx + 12, my + 24, "EFFECTS", LBLUE);
    for (idx, d) in defs.iter().enumerate() {
        let (ix, iy, iw, ih) = fx_assist::item_rect(idx);
        let selected = idx == state.def_index;
        let bg = if selected {
            CURSOR_BG
        } else if (idx / fx_assist::LIST_ROWS) % 2 == 0 {
            0x000C1C
        } else {
            PANEL_BG
        };
        let cat_col = fx_assist::category_color(d.category);
        f.fill(ix, iy, iw, ih, bg);
        f.rect(
            ix,
            iy,
            iw,
            ih,
            if selected { YELLOW } else { PANEL_LINE_DIM },
        );
        f.fill(ix + 1, iy + 2, 2, ih - 4, cat_col);
        let label = format!("{} {}", d.code, d.name);
        let col = if selected {
            YELLOW
        } else if d.fixed_hi.is_some() {
            cat_col
        } else {
            WHITE
        };
        f.text_lim(ix + 6, iy + 4, &label, col, 19);
        spot(spots, ix, iy, iw, ih, Action::FxAssistSelect(idx));
    }

    // ---- Right detail panel ---------------------------------------------
    let rx = mx + 362;
    let ry = my + 22;
    let rw = 510;
    let rh = 356;
    f.fill(rx, ry, rw, rh, PANEL_BG);
    f.rect(rx, ry, rw, rh, PANEL_LINE);

    let cat_col = fx_assist::category_color(def.category);
    f.fill(rx + 10, ry + 5, 30, 22, 0x000044);
    f.rect(rx + 10, ry + 5, 30, 22, cat_col);
    f.text_center(rx + 25, ry + 12, def.code, YELLOW);
    f.text_lim(rx + 48, ry + 7, def.name, YELLOW, 26);
    f.text_lim(rx + 48, ry + 18, def.category, cat_col, 16);

    let cell_code = if def.effect == 0 && state.param == 0 {
        "---".to_string()
    } else {
        format!("{}{:02X}", effect_to_char(def.effect), state.param)
    };
    let head_hex = format!("CELL {}", cell_code);
    let hx = rx + rw - 10 - head_hex.chars().count() as i32 * 8;
    f.text(hx, ry + 11, &head_hex, LCYAN);

    let desc = wrap_text(def.desc, 60);
    for (i, line) in desc.iter().take(2).enumerate() {
        f.text(rx + 10, ry + 34 + i as i32 * 10, line, LGRAY);
    }

    // Parameter controls.
    let nctl = state.step_count();
    let active = state.active_control.min(nctl.saturating_sub(1));
    for ci in 0..nctl {
        let ctrl = &def.controls[ci];
        let by = fx_assist::control_block_y(ci);
        let is_active = ci == active;
        let lx = rx + 10;
        let label = format!("{}{}", if is_active { "> " } else { "  " }, ctrl.label);
        f.text_lim(lx, by, &label, if is_active { YELLOW } else { LBLUE }, 27);
        let val = ctrl.field.get(state.param);
        let vtxt = fx_assist::format_control_value(def, ctrl, val);
        f.text_lim(
            rx + 238,
            by,
            &vtxt,
            if is_active { WHITE } else { LGRAY },
            32,
        );

        let minus_x = rx + 10;
        let plus_x = rx + 472;
        let btn_y = by + 10;
        let step = (ctrl.step.max(1)) as i32;
        f.button(minus_x, btn_y, 28, 16, "-", WHITE, 0x000066, false);
        spot(
            spots,
            minus_x,
            btn_y,
            28,
            16,
            Action::FxAssistStep(ci, -step),
        );
        f.button(plus_x, btn_y, 28, 16, "+", WHITE, 0x000066, false);
        spot(spots, plus_x, btn_y, 28, 16, Action::FxAssistStep(ci, step));

        let (sx, sy, sw, sh) = fx_assist::slider_rect(ci);
        f.fill(sx, sy, sw, sh, 0x000810);
        f.rect(sx, sy, sw, sh, PANEL_LINE_DIM);
        for k in 1..4 {
            let gx = sx + sw * k / 4;
            f.vline(gx, sy + sh - 2, 2, PANEL_LINE_DIM);
        }
        let max = ctrl.field.max().max(1) as f32;
        let frac = (val as f32 / max).clamp(0.0, 1.0);
        let filled = (frac * sw as f32).round() as i32;
        if filled > 1 {
            f.fill(
                sx + 1,
                sy + 1,
                filled - 1,
                sh - 2,
                if is_active { LCYAN } else { 0x225588 },
            );
        }
        let tx = (sx + filled - 2).clamp(sx, sx + sw - 5);
        f.fill(
            tx,
            sy - 1,
            5,
            sh + 2,
            if is_active { YELLOW } else { LBLUE },
        );

        // Quick fraction chips.
        let fracs = fx_assist::fraction_presets(ctrl.field.max());
        let mut cx = rx + 10;
        for v in &fracs {
            let label = fx_assist::fraction_chip_label(ctrl.field, *v, ctrl.field.max());
            let bw = 52;
            f.button(cx, by + 32, bw, 14, &label, LGRAY, 0x000066, *v == val);
            spot(
                spots,
                cx,
                by + 32,
                bw,
                14,
                Action::FxAssistSetControl(ci, *v),
            );
            cx += bw + 3;
        }
    }

    // Curated presets for popular effects.
    let presets = fx_assist::presets_for(state.def_index);
    if !presets.is_empty() {
        let py = my + 192;
        f.text(rx + 10, py, "QUICK PRESETS", LBLUE);
        let mut cx = rx + 10;
        for (value, label) in presets.iter().take(6) {
            let bw = (label.chars().count() as i32 * 8 + 12).max(44);
            if cx + bw > rx + rw - 8 {
                break;
            }
            f.button(
                cx,
                py + 12,
                bw,
                16,
                label,
                WHITE,
                0x000066,
                *value == state.param,
            );
            spot(spots, cx, py + 12, bw, 16, Action::FxAssistSetParam(*value));
            cx += bw + 4;
        }
    }

    // Live result summary.
    let box_y = my + 240;
    f.fill(rx + 8, box_y, rw - 16, 48, 0x000818);
    f.rect(rx + 8, box_y, rw - 16, 48, PANEL_LINE_DIM);
    let summary = fx_assist::effect_summary(def, state.param);
    f.text_lim(
        rx + 14,
        box_y + 7,
        &format!("RESULT  {}   {}", cell_code, summary),
        LCYAN,
        60,
    );
    let target = format!(
        "TARGET  Pattern {:02X}  Row {:02X}  Ch {:02X}",
        state.target_pat,
        state.target_row,
        state.target_ch + 1
    );
    f.text_lim(rx + 14, box_y + 22, &target, 0x88AACC, 60);
    f.text_lim(
        rx + 14,
        box_y + 34,
        "Sliders, +/-, chips and presets update the result live.",
        0x557799,
        60,
    );

    // Footer actions.
    let by = my + 390;
    f.button(mx + 12, by, 116, 18, "APPLY [Enter]", WHITE, 0x000066, true);
    spot(spots, mx + 12, by, 116, 18, Action::FxAssistApply);
    f.button(
        mx + 134,
        by,
        196,
        18,
        "APPLY+NEXT [Shift+Enter]",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, mx + 134, by, 196, 18, Action::FxAssistApplyNext);
    f.button(mx + 336, by, 86, 18, "CLEAR FX", WHITE, 0x000066, false);
    spot(spots, mx + 336, by, 86, 18, Action::FxAssistClear);
    f.button(mx + 428, by, 72, 18, "CLOSE", WHITE, 0x000066, false);
    spot(spots, mx + 428, by, 72, 18, Action::FxAssistCancel);

    f.text_lim(
        mx + 12,
        my + 418,
        "Up/Down effect   Tab field   Left/Right step   Wheel adjust   1-5 quick values",
        0x88AACC,
        100,
    );
    f.text_lim(
        mx + 12,
        my + 430,
        "Enter applies and closes; Shift+Enter applies and advances one row; Esc cancels.",
        0x6688AA,
        100,
    );
}

fn modal_frame(
    f: &mut Frame,
    spots: &mut Vec<Hotspot>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    title: &str,
) {
    f.fill(x + 3, y + 3, w, h, 0x000000);
    f.fill(x, y, w, h, PANEL_BG);
    f.rect(x, y, w, h, WHITE);
    f.fill(x + 1, y + 1, w - 2, 15, PANEL_HEAD);
    let title_chars = ((w - 40) / 8).max(1) as usize;
    f.text_lim(x + 8, y + 4, title, WHITE, title_chars);
    // Consistent `?` button in the top-right of every dialog.
    let hb_x = x + w - 19;
    let hb_y = y + 2;
    f.fill(hb_x, hb_y, 16, 12, 0x000044);
    f.rect(hb_x, hb_y, 16, 12, LBLUE);
    f.text(hb_x + 4, hb_y + 2, "?", YELLOW);
    spot(spots, hb_x, hb_y, 16, 12, Action::OpenContextHelp);
    f.hline(x + 1, y + 16, w - 2, PANEL_LINE);
}

fn draw_message_modal(
    f: &mut Frame,
    title: &str,
    lines: &[String],
    error: bool,
    spots: &mut Vec<Hotspot>,
) {
    let w = 480;
    let line_count = lines.len().max(1) as i32;
    let h = 86 + line_count * 11;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    modal_frame(f, spots, x, y, w, h, title);
    let mut ty = y + 26;
    for line in lines {
        f.text_lim(x + 14, ty, line, if error { LRED } else { WHITE }, 56);
        ty += 11;
    }
    f.button(
        x + w / 2 - 32,
        y + h - 24,
        64,
        16,
        "OK",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, x + w / 2 - 32, y + h - 24, 64, 16, Action::DialogOk);
}

fn draw_confirm_modal(f: &mut Frame, title: &str, message: &str, spots: &mut Vec<Hotspot>) {
    let w = 420;
    let lines = wrap_text(message, 46);
    let h = 86 + lines.len() as i32 * 11;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    modal_frame(f, spots, x, y, w, h, title);
    let mut ty = y + 26;
    for line in &lines {
        f.text(x + 14, ty, line, WHITE);
        ty += 11;
    }
    f.button(x + 92, y + h - 26, 96, 17, "Yes", WHITE, 0x000066, false);
    spot(spots, x + 92, y + h - 26, 96, 17, Action::ConfirmYes);
    f.button(
        x + w - 188,
        y + h - 26,
        96,
        17,
        "No",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, x + w - 188, y + h - 26, 96, 17, Action::ConfirmNo);
}

fn draw_prompt_modal(
    f: &mut Frame,
    title: &str,
    value: &str,
    max_len: usize,
    help: &str,
    spots: &mut Vec<Hotspot>,
) {
    let w = 440;
    let h = 108;
    let x = (SCREEN_W as i32 - w) / 2;
    let y = (SCREEN_H as i32 - h) / 2;
    modal_frame(f, spots, x, y, w, h, title);
    f.fill(x + 14, y + 27, w - 28, 16, BLACK);
    f.rect(x + 14, y + 27, w - 28, 16, LBLUE);
    let shown = take_chars(value, max_len);
    let tx = f.text(x + 18, y + 31, &shown, WHITE);
    if shown.chars().count() < max_len {
        f.fill(tx, y + 31, 6, 9, YELLOW);
    }
    f.text(
        x + 14,
        y + 49,
        &format!("{}/{} chars  -  {help}", shown.chars().count(), max_len),
        DGRAY,
    );
    f.button(
        x + w - 188,
        y + h - 25,
        80,
        16,
        "OK",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, x + w - 188, y + h - 25, 80, 16, Action::PromptOk);
    f.button(
        x + w - 100,
        y + h - 25,
        84,
        16,
        "Cancel",
        WHITE,
        0x000066,
        false,
    );
    spot(spots, x + w - 100, y + h - 25, 84, 16, Action::PromptCancel);
}

fn file_mode_title(mode: FileMode) -> &'static str {
    match mode {
        FileMode::OpenModule => "OPEN MODULE / PROJECT",
        FileMode::SaveModule => "SAVE MODULE AS XM",
        FileMode::SaveProject => "SAVE LOOMTRAK PROJECT",
        FileMode::ExportWav => "EXPORT SONG TO WAV",
        FileMode::ExportPatternWav => "EXPORT CURRENT PATTERN TO WAV",
        FileMode::ExportMod => "EXPORT AS PROTRAKER MOD",
        FileMode::ImportSample => "IMPORT WAV SAMPLE",
    }
}

fn draw_file_modal(
    f: &mut Frame,
    _app: &App,
    _eng: &Engine,
    state: &FileState,
    spots: &mut Vec<Hotspot>,
) {
    let x = (SCREEN_W as i32 - 720) / 2;
    let y = (SCREEN_H as i32 - 400) / 2;
    let w = 720;
    let h = 400;
    let filename_mode = matches!(
        state.mode,
        FileMode::SaveModule
            | FileMode::SaveProject
            | FileMode::ExportWav
            | FileMode::ExportPatternWav
            | FileMode::ExportMod
    );
    modal_frame(f, spots, x, y, w, h, file_mode_title(state.mode));

    // Current directory line (show the tail if too long).
    let dir_str = state.dir.display().to_string();
    let dir_tail: String = {
        let chars: Vec<char> = dir_str.chars().collect();
        if chars.len() > 66 {
            let mut s = String::from("..");
            s.extend(chars[chars.len() - 64..].iter());
            s
        } else {
            dir_str
        }
    };
    f.text(x + 10, y + 22, "DIR", DGRAY);
    f.text_lim(x + 36, y + 22, &dir_tail, LCYAN, 64);

    // List area.
    let lx = x + 10;
    let ly = y + 36;
    let lw = w - 32;
    let lh = FILE_VISIBLE_ROWS as i32 * 14;
    f.fill(lx, ly, lw + 10, lh, 0x000008);
    f.rect(lx, ly, lw + 10, lh, PANEL_LINE_DIM);
    let total = state.entries.len();
    let mut scroll = state.scroll;
    if state.selected < scroll {
        scroll = state.selected;
    } else if state.selected >= scroll + FILE_VISIBLE_ROWS {
        scroll = state.selected + 1 - FILE_VISIBLE_ROWS;
    }
    for i in 0..FILE_VISIBLE_ROWS {
        let ei = scroll + i;
        if ei >= total {
            break;
        }
        let row_y = ly + 2 + i as i32 * 14;
        let e = &state.entries[ei];
        let selected = ei == state.selected;
        if selected {
            f.fill(
                lx + 1,
                row_y,
                lw + 7,
                13,
                if state.filename_focus && filename_mode {
                    CURSOR_BG2
                } else {
                    CURSOR_BG
                },
            );
        }
        let label = if e.is_dir {
            format!("[DIR] {}/", e.name)
        } else {
            e.name.clone()
        };
        let col = if selected {
            YELLOW
        } else if e.is_dir {
            LCYAN
        } else {
            LGRAY
        };
        f.text_lim(lx + 5, row_y + 3, &label, col, ((lw - 12) / 8) as usize);
        spot(spots, lx + 1, row_y, lw + 7, 14, Action::FileEntry(ei));
    }
    f.scrollbar_v(
        FILE_SCROLL_X,
        FILE_SCROLL_Y,
        FILE_SCROLL_W,
        FILE_SCROLL_H,
        total,
        FILE_VISIBLE_ROWS,
        scroll,
    );
    if total == 0 {
        f.text(lx + 8, ly + 6, "(empty directory)", DGRAY);
    }

    // Filename field for save/export.
    let mut next_y = ly + lh + 8;
    if filename_mode {
        f.text(lx, next_y + 4, "File", DGRAY);
        let fx = lx + 36;
        let fw = 360;
        let fy = next_y;
        f.fill(fx, fy, fw, 16, BLACK);
        f.rect(
            fx,
            fy,
            fw,
            16,
            if state.filename_focus {
                YELLOW
            } else {
                PANEL_LINE
            },
        );
        let shown_tail: String = {
            let chars: Vec<char> = state.filename.chars().collect();
            if chars.len() > 42 {
                chars[chars.len() - 42..].iter().collect()
            } else {
                state.filename.clone()
            }
        };
        let tx = f.text(fx + 4, fy + 4, &shown_tail, WHITE);
        if state.filename_focus {
            f.fill(tx, fy + 4, 6, 9, YELLOW);
        }
        spot(spots, fx, fy, fw, 16, Action::FileFocusFilename);
        f.text(fx + fw + 10, fy + 4, "Tab: list/name", DGRAY);
        next_y += 20;
    }

    // Error or instructions.
    if let Some(err) = &state.error {
        f.text_lim(lx, next_y + 2, err, LRED, 66);
    } else {
        let hint = match state.mode {
            FileMode::OpenModule => "Enter/click: open   Backspace: parent   Esc: cancel",
            FileMode::ImportSample => "Enter/click: import WAV   Backspace: parent   Esc: cancel",
            _ => "Enter: save   click file: use name   Tab: switch focus",
        };
        f.text(lx, next_y + 2, hint, 0x6688AA);
    }

    // Buttons.
    let by = y + h - 26;
    let confirm_label = match state.mode {
        FileMode::OpenModule => "Open",
        FileMode::ImportSample => "Import",
        FileMode::SaveModule | FileMode::SaveProject => "Save",
        FileMode::ExportWav | FileMode::ExportPatternWav | FileMode::ExportMod => "Export",
    };
    f.button(lx, by, 56, 17, "Up", WHITE, 0x000066, false);
    spot(spots, lx, by, 56, 17, Action::FileUp);
    f.button(
        x + w - 190,
        by,
        86,
        17,
        confirm_label,
        WHITE,
        0x000066,
        true,
    );
    spot(spots, x + w - 190, by, 86, 17, Action::FileConfirm);
    f.button(x + w - 96, by, 84, 17, "Cancel", WHITE, 0x000066, false);
    spot(spots, x + w - 96, by, 84, 17, Action::FileCancel);
}

/// Song Info "Format" label: the source file format of the loaded module.
pub fn source_format_label(module: &Module) -> &'static str {
    let path_ext = module
        .path
        .as_ref()
        .and_then(|p| p.extension())
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match path_ext.as_str() {
        "loomtrak" => "LoomTrak project (XM data + arranger matrix)",
        "xm" => "FastTracker II XM 1.04 module",
        "mod" => "ProTracker 31-sample MOD (loaded as LoomTrak module)",
        "s3m" => "Scream Tracker 3 S3M (converted; saves as XM)",
        "it" => "Impulse Tracker IT (converted; saves as XM)",
        _ if module.path.is_some() && module.tracker == "S3M import" => {
            "Scream Tracker 3 S3M (converted; saves as XM)"
        }
        _ if module.path.is_some() && module.tracker == "IT import" => {
            "Impulse Tracker IT (converted; saves as XM)"
        }
        _ => "New / unsaved LoomTrak module",
    }
}
