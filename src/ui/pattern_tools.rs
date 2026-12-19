//! Selection batch tools ("Advanced Edit"-lite) definitions and dialog state.

use crate::model::MAX_ROWS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    FillDown,
    Reverse,
    FadeOut,
    FadeIn,
    Echo,
    LogInterpolate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamKind {
    FillEndRow,
    EchoOffset,
    EchoCopies,
    EchoDecay,
}

impl ParamKind {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            0 => ParamKind::FillEndRow,
            1 => ParamKind::EchoOffset,
            2 => ParamKind::EchoCopies,
            _ => ParamKind::EchoDecay,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ControlDef {
    pub param: ParamKind,
    pub label: &'static str,
    pub min: usize,
    pub max: usize,
    pub step: i32,
}

pub struct ToolDef {
    pub kind: ToolKind,
    pub name: &'static str,
    pub desc: &'static str,
    pub controls: &'static [ControlDef],
}

const FILL_CONTROLS: [ControlDef; 1] = [ControlDef {
    param: ParamKind::FillEndRow,
    label: "End row",
    min: 0,
    max: MAX_ROWS - 1,
    step: 1,
}];

const ECHO_CONTROLS: [ControlDef; 3] = [
    ControlDef {
        param: ParamKind::EchoOffset,
        label: "Offset",
        min: 1,
        max: MAX_ROWS - 1,
        step: 1,
    },
    ControlDef {
        param: ParamKind::EchoCopies,
        label: "Copies",
        min: 1,
        max: 16,
        step: 1,
    },
    ControlDef {
        param: ParamKind::EchoDecay,
        label: "Decay",
        min: 5,
        max: 100,
        step: 5,
    },
];

pub static TOOLS: &[ToolDef] = &[
    ToolDef {
        kind: ToolKind::FillDown,
        name: "FILL DOWN",
        desc: "Repeat the selected rows downward through End row (row offsets are tiled).",
        controls: &FILL_CONTROLS,
    },
    ToolDef {
        kind: ToolKind::Reverse,
        name: "REVERSE",
        desc: "Reverse the selected rows vertically in each selected channel.",
        controls: &[],
    },
    ToolDef {
        kind: ToolKind::FadeOut,
        name: "FADE OUT",
        desc:
            "Write a linear volume fade-out across selected rows (starts at the top volume or 64).",
        controls: &[],
    },
    ToolDef {
        kind: ToolKind::FadeIn,
        name: "FADE IN",
        desc:
            "Write a linear volume fade-in across selected rows (ends at the bottom volume or 64).",
        controls: &[],
    },
    ToolDef {
        kind: ToolKind::Echo,
        name: "ECHO",
        desc: "Repeat selected non-empty cells after the selection with decreasing set-volume.",
        controls: &ECHO_CONTROLS,
    },
    ToolDef {
        kind: ToolKind::LogInterpolate,
        name: "LOG INTERP",
        desc: "Interpolate matching volume endpoints on a logarithmic curve (effects stay linear).",
        controls: &[],
    },
];

pub fn tool_count() -> usize {
    TOOLS.len()
}

pub fn tool_at(index: usize) -> &'static ToolDef {
    &TOOLS[index % TOOLS.len()]
}

#[derive(Clone, Debug)]
pub struct PatternToolsState {
    pub tool_index: usize,
    pub active_control: usize,
    pub fill_end_row: usize,
    pub echo_offset: usize,
    pub echo_copies: usize,
    pub echo_decay: usize,
    /// Inline validation/status message shown in the dialog.
    pub message: String,
}

impl PatternToolsState {
    pub fn new(rows: usize, selection_height: usize, tool_index: usize) -> Self {
        Self {
            tool_index: tool_index.min(TOOLS.len().saturating_sub(1)),
            active_control: 0,
            fill_end_row: rows.saturating_sub(1),
            echo_offset: selection_height.clamp(1, MAX_ROWS - 1),
            echo_copies: 3,
            echo_decay: 50,
            message: String::new(),
        }
    }

    pub fn tool(&self) -> &'static ToolDef {
        tool_at(self.tool_index)
    }

    pub fn select_tool(&mut self, index: usize) {
        self.tool_index = index % TOOLS.len();
        self.active_control = 0;
        self.message.clear();
    }

    pub fn cycle_control(&mut self, dir: i32) {
        let n = self.tool().controls.len();
        if n == 0 {
            self.active_control = 0;
            return;
        }
        self.active_control = ((self.active_control as i32 + dir).rem_euclid(n as i32)) as usize;
    }

    pub fn active_control_def(&self) -> Option<&'static ControlDef> {
        self.tool().controls.get(self.active_control)
    }

    pub fn get_param(&self, param: ParamKind) -> usize {
        match param {
            ParamKind::FillEndRow => self.fill_end_row,
            ParamKind::EchoOffset => self.echo_offset,
            ParamKind::EchoCopies => self.echo_copies,
            ParamKind::EchoDecay => self.echo_decay,
        }
    }

    pub fn set_param(&mut self, param: ParamKind, value: usize) {
        match param {
            ParamKind::FillEndRow => self.fill_end_row = value.min(MAX_ROWS - 1),
            ParamKind::EchoOffset => self.echo_offset = value.clamp(1, MAX_ROWS - 1),
            ParamKind::EchoCopies => self.echo_copies = value.clamp(1, 16),
            ParamKind::EchoDecay => self.echo_decay = value.clamp(5, 100),
        }
    }

    pub fn step_param(&mut self, param: ParamKind, delta: i32) {
        let step = self
            .tool()
            .controls
            .iter()
            .find(|c| c.param == param)
            .map(|c| c.step.max(1))
            .unwrap_or(1);
        let cur = self.get_param(param) as i32;
        let next = cur.saturating_add(delta.saturating_mul(step));
        // Let set_param clamp using the per-parameter ranges.
        let (min, max) = match param {
            ParamKind::FillEndRow => (0i32, (MAX_ROWS - 1) as i32),
            ParamKind::EchoOffset => (1, (MAX_ROWS - 1) as i32),
            ParamKind::EchoCopies => (1, 16),
            ParamKind::EchoDecay => (5, 100),
        };
        self.set_param(param, next.clamp(min, max) as usize);
    }

    pub fn step_active(&mut self, delta: i32) {
        if let Some(c) = self.active_control_def() {
            self.step_param(c.param, delta);
        }
    }

    pub fn format_param(param: ParamKind, value: usize) -> String {
        match param {
            ParamKind::FillEndRow | ParamKind::EchoOffset => format!("{:02X}", value),
            ParamKind::EchoCopies => format!("{}", value),
            ParamKind::EchoDecay => format!("{}%", value),
        }
    }
}
