//! Shared pixel geometry constants and small layout helpers.

/// Width of the main workspace (deck, tabs, pattern view). The rest of the
/// 960x540 logical screen is a persistent sidebar. Sized so the pattern grid
/// shows 8 channels with 2px gaps plus the row scrollbar.
pub const MAIN_W: i32 = 686;
pub const TOP_H: i32 = 16;
pub const DECK_Y: i32 = 16;
pub const DECK_H: i32 = 112;
pub const TABS_Y: i32 = 128;
pub const TABS_H: i32 = 16;
pub const CONTENT_Y: i32 = 144;
/// Bottom of the editor rows on the classic 640x400-size screens (Instrument,
/// Sample, Orders, Help). Pattern and Jam extend further down to STATUS_Y.
pub const CONTENT_BOTTOM: i32 = 384;
pub const STATUS_Y: i32 = 524;
pub const STATUS_H: i32 = 16;

// Persistent right sidebar (shown on every screen).
pub const SIDEBAR_X: i32 = 686;
pub const SIDEBAR_Y: i32 = 16;
pub const SIDEBAR_W: i32 = 274;
pub const SIDEBAR_H: i32 = 508;
pub const SIDEBAR_INSTRUMENTS_Y: i32 = 18;
pub const SIDEBAR_INSTRUMENTS_H: i32 = 150;
pub const SIDEBAR_INSTRUMENTS_VISIBLE: usize = 15;
/// Compact clickable DSP/peak/limiter strip between Instruments and Mixer.
pub const SIDEBAR_AUDIO_Y: i32 = 170;
pub const SIDEBAR_AUDIO_H: i32 = 16;
pub const SIDEBAR_MIXER_Y: i32 = 188;
pub const SIDEBAR_MIXER_H: i32 = 188;
pub const SIDEBAR_MIX_CHANNELS: usize = 10;
pub const SIDEBAR_MIX_ROW_H: i32 = 16;
pub const SIDEBAR_MIX_Y: i32 = 202;
/// Sidebar mixer inner x origin (matches the 2px panel inset).
pub const SIDEBAR_MIX_OX: i32 = SIDEBAR_X + 2;
pub const SIDEBAR_MIX_CH_X: i32 = SIDEBAR_MIX_OX + 4;
pub const SIDEBAR_MIX_NOTE_X: i32 = SIDEBAR_MIX_OX + 24;
pub const SIDEBAR_MIX_INS_X: i32 = SIDEBAR_MIX_OX + 48;
pub const SIDEBAR_MIX_VOL_TEXT_X: i32 = SIDEBAR_MIX_OX + 76;
pub const SIDEBAR_MIX_VOL_TEXT_W: i32 = 24;
pub const SIDEBAR_MIX_VOL_BAR_X: i32 = SIDEBAR_MIX_OX + 104;
pub const SIDEBAR_MIX_VOL_BAR_W: i32 = 46;
pub const SIDEBAR_MIX_VU_X: i32 = SIDEBAR_MIX_OX + 154;
pub const SIDEBAR_MIX_VU_W: i32 = 36;
pub const SIDEBAR_MIX_MUTE_X: i32 = SIDEBAR_MIX_OX + 194;
pub const SIDEBAR_MIX_SOLO_X: i32 = SIDEBAR_MIX_OX + 232;
pub const SIDEBAR_MIX_BTN_W: i32 = 34;
/// Master volume strip in the mixer panel footer.
pub const SIDEBAR_MASTER_Y: i32 = SIDEBAR_MIXER_Y + SIDEBAR_MIXER_H - 14;
pub const SIDEBAR_MASTER_H: i32 = 12;
pub const SIDEBAR_MASTER_DEC_X: i32 = SIDEBAR_MIX_OX + 38;
pub const SIDEBAR_MASTER_VAL_X: i32 = SIDEBAR_MIX_OX + 54;
pub const SIDEBAR_MASTER_VAL_W: i32 = 32;
pub const SIDEBAR_MASTER_INC_X: i32 = SIDEBAR_MIX_OX + 88;
pub const SIDEBAR_MASTER_STEP_W: i32 = 14;
pub const SIDEBAR_MASTER_BAR_X: i32 = SIDEBAR_MIX_OX + 106;
pub const SIDEBAR_MASTER_BAR_W: i32 = 124;
/// Master FX rack button at the end of the MSTR row (lit while active).
pub const SIDEBAR_MASTER_FX_X: i32 = SIDEBAR_MASTER_BAR_X + SIDEBAR_MASTER_BAR_W + 4;
pub const SIDEBAR_MASTER_FX_W: i32 = 32;
pub const SIDEBAR_INSPECTOR_Y: i32 = 380;
pub const SIDEBAR_INSPECTOR_H: i32 = 142;

// Bottom panels under the classic-height editors.
pub const BOTTOM_PANEL_Y: i32 = 386;
pub const BOTTOM_PANEL_H: i32 = 136;

// Pattern editor geometry.
pub const PAT_GUTTER: i32 = 24;
pub const PAT_CELL_W: i32 = 82;
pub const PAT_COLS: i32 = 10; // 3 note + 2 instrument + 2 volume + 3 effect/param
pub const PAT_VISIBLE_CHANNELS: usize = 8;
pub const PAT_HEADER_Y: i32 = 144;
pub const PAT_HEADER_H: i32 = 10;
pub const PAT_ROWS_Y: i32 = 154;
pub const PAT_ROW_H: i32 = 10;
pub const PAT_VISIBLE_ROWS: usize = 35;
/// Row index (within the 35 visible rows) where the active playback row is
/// kept centered during smooth follow.
pub const PAT_CENTER_ROW: i32 = (PAT_VISIBLE_ROWS as i32) / 2;

/// Compute the signed top row index and sub-row pixel offset for a centered
/// follow viewport at `play_row + progress`.
pub fn centered_scroll_origin(play_row: usize, progress: f32) -> (i32, i32) {
    let top_f = play_row as f32 + progress.clamp(0.0, 1.0) - PAT_CENTER_ROW as f32;
    let mut top = top_f.floor() as i32;
    let mut offset = ((top_f - top as f32) * PAT_ROW_H as f32).round() as i32;
    if offset >= PAT_ROW_H {
        top += 1;
        offset = 0;
    }
    (top, offset.clamp(0, PAT_ROW_H - 1))
}
/// Clickable Pattern toolbar (tools, edit step, wrap, record, copy scope, chord).
pub const PAT_TOOLBAR_Y: i32 = PAT_ROWS_Y + PAT_VISIBLE_ROWS as i32 * PAT_ROW_H;
pub const PAT_TOOLBAR_H: i32 = 10;
/// Horizontal channel scrollbar strip directly under the pattern toolbar.
pub const PAT_SCROLL_Y: i32 = PAT_TOOLBAR_Y + PAT_TOOLBAR_H;
pub const PAT_SCROLL_H: i32 = 10;
pub const PAT_CH_ARROW_L_X: i32 = 2;
pub const PAT_CH_ARROW_W: i32 = 14;
pub const PAT_CH_LABEL_X: i32 = 20;
pub const PAT_CH_TRACK_X: i32 = 120;
pub const PAT_CH_TRACK_W: i32 = MAIN_W - PAT_CH_TRACK_X - 22;
pub const PAT_CH_ARROW_R_X: i32 = MAIN_W - 18;

/// Thumb `(x, width)` of the pattern channel scrollbar.
pub fn pat_channel_thumb(scroll_channel: usize, total_channels: usize) -> (i32, i32) {
    let max_scroll = total_channels.saturating_sub(PAT_VISIBLE_CHANNELS);
    if max_scroll == 0 {
        return (PAT_CH_TRACK_X, PAT_CH_TRACK_W);
    }
    let ratio = PAT_VISIBLE_CHANNELS as f32 / total_channels.max(1) as f32;
    let thumb_w = ((ratio * PAT_CH_TRACK_W as f32).round() as i32)
        .max(24)
        .min(PAT_CH_TRACK_W);
    let pos = ((scroll_channel.min(max_scroll) as f32 / max_scroll as f32)
        * (PAT_CH_TRACK_W - thumb_w) as f32)
        .round() as i32;
    (PAT_CH_TRACK_X + pos, thumb_w)
}

/// Resolve a thumb left-edge x coordinate into a channel scroll offset.
pub fn pat_channel_from_thumb_x(thumb_x: i32, total_channels: usize) -> usize {
    let max_scroll = total_channels.saturating_sub(PAT_VISIBLE_CHANNELS);
    if max_scroll == 0 {
        return 0;
    }
    let (_, thumb_w) = pat_channel_thumb(0, total_channels);
    let span = (PAT_CH_TRACK_W - thumb_w).max(1);
    let rel = (thumb_x - PAT_CH_TRACK_X).clamp(0, span);
    ((rel as f32 / span as f32) * max_scroll as f32).round() as usize
}

// Instrument editor.
pub const INS_GRAPH_X: i32 = 8;
pub const INS_GRAPH_Y: i32 = 178;
pub const INS_GRAPH_W: i32 = 304;
pub const INS_GRAPH_H: i32 = 92;
pub const INS_FIELDS_Y: i32 = 274;
pub const INS_VIB_Y: i32 = 291;
pub const INS_MAP_X: i32 = 8;
pub const INS_MAP_Y: i32 = 313;
pub const INS_MAP_COLS: i32 = 12;
pub const INS_MAP_ROWS: i32 = 8;
/// Cell pitch: 18px framed cell (16px text + 1px padding each side) plus a
/// 2px gap to the next column so each sample-map code is distinct.
pub const INS_MAP_CW: i32 = 20;
pub const INS_MAP_CH: i32 = 9;
pub const INS_LIST_X: i32 = 324;
pub const INS_LIST_Y: i32 = 160;
pub const INS_LIST_COL_W: i32 = 174;
pub const INS_LIST_ROWS: usize = 8;
pub const INS_LIST_ROW_H: i32 = 14;

// Sample editor.
pub const WAVE_X: i32 = 8;
pub const WAVE_Y: i32 = 176;
pub const WAVE_W: i32 = MAIN_W - 16;
pub const WAVE_H: i32 = 110;
pub const WAVE_LOOP_LANE_H: i32 = 16;
pub const WAVE_SEL_LANE_H: i32 = 12;
pub const WAVE_BODY_Y: i32 = WAVE_Y + WAVE_LOOP_LANE_H + WAVE_SEL_LANE_H;
pub const WAVE_BODY_H: i32 = WAVE_H - WAVE_LOOP_LANE_H - WAVE_SEL_LANE_H;
pub const WAVE_CTRL_Y: i32 = 298;

// Top-deck order list.
pub const DECK_ORDER_X: i32 = 436;
pub const DECK_ORDER_Y: i32 = 28;
pub const DECK_ORDER_ROW_H: i32 = 8;
pub const DECK_ORDER_VISIBLE: usize = 11;
pub const DECK_CH_X: i32 = 537;
pub const DECK_CH_Y: i32 = 28;
pub const DECK_CH_ROW_H: i32 = 9;
pub const DECK_CH_VISIBLE: usize = 10;

// Orders screen list.
pub const ORDERS_LIST_X: i32 = 4;
pub const ORDERS_LIST_Y: i32 = 162;
pub const ORDERS_LIST_W: i32 = 242;
pub const ORDERS_ROW_H: i32 = 12;
pub const ORDERS_VISIBLE: usize = 29;

#[inline]
pub fn rect_contains(x: i32, y: i32, w: i32, h: i32, px: i32, py: i32) -> bool {
    px >= x && py >= y && px < x + w && py < y + h
}

pub fn env_view_ticks(env: &crate::model::Envelope) -> i32 {
    let max_x = env.points.iter().map(|p| p.0).max().unwrap_or(63);
    max_x.max(63).min(1023) as i32
}

/// Shared tick range used by both envelopes in the instrument graph. Drawing
/// and mouse hit-testing must use the same range or clicks miss rendered points
/// whenever one envelope extends further than the active one.
pub fn env_graph_ticks(ins: &crate::model::Instrument) -> i32 {
    env_view_ticks(&ins.vol_env).max(env_view_ticks(&ins.pan_env))
}

/// Convert an envelope point to graph pixel coordinates.
pub fn env_point_px(ticks: i32, x: i32, y: i32, w: i32, h: i32, tx: i32, val: i32) -> (i32, i32) {
    let pad_x = 5;
    let pad_y = 5;
    let gw = (w - pad_x * 2).max(1);
    let gh = (h - pad_y * 2).max(1);
    let px =
        x + pad_x + (tx.clamp(0, ticks) as f32 / ticks.max(1) as f32 * gw as f32).round() as i32;
    let py = y + pad_y + ((64 - val.clamp(0, 64)) as f32 / 64.0 * gh as f32).round() as i32;
    (px, py)
}

/// Convert graph pixel coordinates to envelope tick/value.
pub fn env_px_to_point(ticks: i32, x: i32, y: i32, w: i32, h: i32, px: i32, py: i32) -> (i32, i32) {
    let pad_x = 5;
    let pad_y = 5;
    let gw = (w - pad_x * 2).max(1) as f32;
    let gh = (h - pad_y * 2).max(1) as f32;
    let tx = ((px - (x + pad_x)) as f32 / gw * ticks as f32).round() as i32;
    let val = (64.0 - ((py - (y + pad_y)) as f32 / gh * 64.0)).round() as i32;
    (tx.clamp(0, ticks), val.clamp(0, 64))
}

/// Convert sample index to x coordinate inside the waveform area.
pub fn sample_to_px(idx: usize, len: usize, x: i32, w: i32) -> i32 {
    if len == 0 {
        return x;
    }
    x + ((idx as f32 / len as f32) * w as f32).round() as i32
}

/// Convert an x coordinate inside the waveform area to a sample index (0..len).
pub fn px_to_sample(px: i32, x: i32, w: i32, len: usize) -> usize {
    if len == 0 || w <= 0 {
        return 0;
    }
    let rel = ((px - x) as f32 / w as f32).clamp(0.0, 1.0);
    ((rel * len as f32).floor() as usize).min(len)
}

// Live Jam clip launcher.
pub const JAM_GRID_X: i32 = 6;
pub const JAM_GRID_Y: i32 = 166;
pub const JAM_COLS: usize = 4;
pub const JAM_ROWS: usize = 10;
pub const JAM_CELL_W: i32 = 132;
pub const JAM_CELL_H: i32 = 28;
pub const JAM_GAP_X: i32 = 6;
pub const JAM_GAP_Y: i32 = 4;
pub const JAM_PER_PAGE: usize = JAM_COLS * JAM_ROWS;
pub const JAM_PANEL_X: i32 = 558;
pub const JAM_PANEL_Y: i32 = 150;
pub const JAM_PANEL_W: i32 = 122;
pub const JAM_PANEL_H: i32 = 290;

// Song Arranger screen.
pub const ARR_GUTTER: i32 = 30;
pub const ARR_CELL_W: i32 = 81;
pub const ARR_VIEW_CHANNELS: usize = 8;
pub const ARR_HEADER_Y: i32 = 144;
pub const ARR_COLHEAD_Y: i32 = 160;
pub const ARR_ROWS_Y: i32 = 170;
pub const ARR_ROW_H: i32 = 20;
pub const ARR_VISIBLE: usize = 17;
pub const LANE_PICKER_VISIBLE: usize = 12;
pub const LANE_PICKER_ROW_H: i32 = 16;

/// Clamp a list viewport offset so `selected` stays visible.
pub fn visible_scroll_offset(
    offset: usize,
    selected: usize,
    total: usize,
    visible: usize,
) -> usize {
    let max_scroll = total.saturating_sub(visible);
    let mut s = offset.min(max_scroll);
    if total > 0 {
        if selected < s {
            s = selected;
        } else if selected >= s + visible {
            s = selected + 1 - visible;
        }
    }
    s.min(max_scroll)
}

// Scrollbar geometry (shared by rendering and mouse hit-testing) and helpers.
pub const SIDEBAR_INSTRUMENTS_ROW_H: i32 = 9;
pub const PATTERN_ROWS_SCROLL_X: i32 = MAIN_W - 8;
pub const PATTERN_ROWS_SCROLL_W: i32 = 8;
pub const PATTERN_ROWS_SCROLL_H: i32 = PAT_VISIBLE_ROWS as i32 * PAT_ROW_H;

pub const DECK_ORDER_SCROLL_X: i32 = DECK_ORDER_X + 104 - 9;
pub const DECK_ORDER_SCROLL_Y: i32 = DECK_ORDER_Y;
pub const DECK_ORDER_SCROLL_W: i32 = 7;
pub const DECK_ORDER_SCROLL_H: i32 = DECK_ORDER_VISIBLE as i32 * DECK_ORDER_ROW_H;

pub const ORDERS_SCROLL_X: i32 = 238;
pub const ORDERS_SCROLL_Y: i32 = 162;
pub const ORDERS_SCROLL_W: i32 = 7;
pub const ORDERS_SCROLL_H: i32 = ORDERS_VISIBLE as i32 * ORDERS_ROW_H;

pub const SIDEBAR_INSTRUMENTS_SCROLL_X: i32 = SIDEBAR_X + 2 + (SIDEBAR_W - 4) - 10;
pub const SIDEBAR_INSTRUMENTS_SCROLL_Y: i32 = SIDEBAR_INSTRUMENTS_Y + 12;
pub const SIDEBAR_INSTRUMENTS_SCROLL_W: i32 = 7;
pub const SIDEBAR_INSTRUMENTS_SCROLL_H: i32 =
    SIDEBAR_INSTRUMENTS_VISIBLE as i32 * SIDEBAR_INSTRUMENTS_ROW_H;

// File browser modal (720x400 centered) inner list scrollbar.
pub const FILE_SCROLL_X: i32 = 820;
pub const FILE_SCROLL_Y: i32 = 107;
pub const FILE_SCROLL_W: i32 = 7;
pub const FILE_SCROLL_H: i32 = 278;

// Lane picker modal (480x300 centered) inner list scrollbar.
pub const LANE_PICKER_SCROLL_X: i32 = 699;
pub const LANE_PICKER_SCROLL_Y: i32 = 157;
pub const LANE_PICKER_SCROLL_W: i32 = 7;
pub const LANE_PICKER_SCROLL_H: i32 = 190;

/// Thumb `(absolute top, length)` matching `Frame::scrollbar_v` drawing math.
pub fn vscroll_thumb(y: i32, h: i32, total: usize, visible: usize, offset: usize) -> (i32, i32) {
    let track = (h - 2).max(1) as f32;
    let max_off = total.saturating_sub(visible);
    if total == 0 || max_off == 0 {
        return (y + 1, (h - 2).max(1));
    }
    let thumb_len = (((visible as f32 / total as f32) * track).max(8.0) as i32).min(h - 2);
    let pos = (offset.min(max_off) as f32 / max_off as f32) * (track - thumb_len as f32);
    (y + 1 + pos as i32, thumb_len)
}

/// Resolve a desired thumb top back into a scroll offset.
pub fn vscroll_offset_for_thumb(
    y: i32,
    h: i32,
    total: usize,
    visible: usize,
    thumb_top: i32,
) -> usize {
    let track = (h - 2).max(1) as f32;
    let max_off = total.saturating_sub(visible);
    if total == 0 || max_off == 0 {
        return 0;
    }
    let thumb_len = (((visible as f32 / total as f32) * track).max(8.0) as i32).min(h - 2);
    let span = (track - thumb_len as f32).max(1.0);
    let rel = (thumb_top - (y + 1)) as f32;
    ((rel.clamp(0.0, span) / span) * max_off as f32).round() as usize
}
