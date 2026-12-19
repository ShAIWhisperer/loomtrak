//! Sound Lab dialog state: preset selection and parameter editing for the
//! offline sample synthesizer in `crate::synth`.

use crate::synth::{self, ControlDef, SoundModel, SoundParam, SoundParams};

#[derive(Clone, Debug)]
pub struct SoundLabState {
    pub preset_index: usize,
    pub active_control: usize,
    pub params: SoundParams,
    /// Inline validation/status message shown in the dialog.
    pub message: String,
}

impl SoundLabState {
    pub fn new(preset_index: usize) -> Self {
        let idx = preset_index % synth::preset_count();
        let params = synth::preset_params(idx);
        Self {
            preset_index: idx,
            active_control: 0,
            params,
            message: String::new(),
        }
    }

    pub fn preset_name(&self) -> &'static str {
        synth::preset_info(self.preset_index).name
    }

    pub fn model(&self) -> SoundModel {
        self.params.model
    }

    pub fn select_preset(&mut self, index: usize) {
        let idx = index % synth::preset_count();
        self.preset_index = idx;
        self.params = synth::preset_params(idx);
        self.active_control = 0;
        self.message.clear();
    }

    pub fn controls(&self) -> &'static [ControlDef] {
        self.params.controls()
    }

    pub fn clamp_active_control(&mut self) {
        let n = self.controls().len();
        if n == 0 {
            self.active_control = 0;
        } else if self.active_control >= n {
            self.active_control = n - 1;
        }
    }

    pub fn cycle_control(&mut self, dir: i32) {
        let n = self.controls().len();
        if n == 0 {
            self.active_control = 0;
            return;
        }
        self.active_control = ((self.active_control as i32 + dir).rem_euclid(n as i32)) as usize;
    }

    pub fn step_param(&mut self, param: SoundParam, delta: i32) {
        let def = synth::param_def(param);
        let current = self.params.get_param(param);
        let next = current.saturating_add(delta.saturating_mul(def.step.max(1)));
        self.params.set_param(param, next);
        self.clamp_active_control();
        self.message.clear();
    }

    pub fn step_active(&mut self, delta: i32) {
        let Some(ctrl) = self.controls().get(self.active_control).copied() else {
            return;
        };
        self.step_param(ctrl.param, delta);
    }

    pub fn reseed(&mut self) {
        self.params.seed = (self.params.seed + 37) % 256;
        self.message.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_switch_and_loop_control_clamp() {
        let mut st = SoundLabState::new(0);
        assert_eq!(st.preset_name(), "Sub Sine");
        assert_eq!(st.model(), SoundModel::Synth);
        // Looped preset: 5 controls; switch Loop off -> 11 controls.
        assert_eq!(st.controls().len(), 5);
        st.step_param(SoundParam::Loop, -1);
        assert_eq!(st.controls().len(), 11);
        st.active_control = 10;
        st.step_param(SoundParam::Loop, 1);
        assert_eq!(st.controls().len(), 5);
        assert_eq!(st.active_control, 4);
        st.select_preset(6);
        assert_eq!(st.preset_name(), "Kick");
        assert_eq!(st.model(), SoundModel::Drum);
        assert_eq!(st.active_control, 0);
    }
}
