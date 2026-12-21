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

    pub fn controls(&self) -> Vec<ControlDef> {
        self.params.controls()
    }

    /// Jump to the first preset of a category (SYNTH/DRUM/FX/CHIP).
    pub fn select_category(&mut self, model: SoundModel) {
        self.select_preset(synth::first_preset_of(model));
    }

    /// Step to the previous/next category, wrapping around.
    pub fn cycle_category(&mut self, dir: i32) {
        let n = SoundModel::ALL.len() as i32;
        let next = (self.model().index() as i32 + dir).rem_euclid(n) as usize;
        self.select_category(SoundModel::ALL[next]);
    }

    /// CHIP parameter pages present for the current chip/waveform (indices
    /// into `synth::CHIP_PAGES`); empty for the other models.
    pub fn pages(&self) -> Vec<usize> {
        if self.model() != SoundModel::Chip {
            return Vec::new();
        }
        let mut pages: Vec<usize> = Vec::new();
        for c in self.controls() {
            let page = synth::chip_page(c.param);
            if !pages.contains(&page) {
                pages.push(page);
            }
        }
        pages
    }

    /// Page holding the active control (CHIP only).
    pub fn active_page(&self) -> usize {
        self.controls()
            .get(self.active_control)
            .map(|c| synth::chip_page(c.param))
            .unwrap_or(0)
    }

    /// Focus the first control on a CHIP page.
    pub fn select_page(&mut self, page: usize) {
        if let Some(idx) = self
            .controls()
            .iter()
            .position(|c| synth::chip_page(c.param) == page)
        {
            self.active_control = idx;
        }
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
        let focused = self.controls().get(self.active_control).map(|c| c.param);
        let current = self.params.get_param(param);
        let next = current.saturating_add(delta.saturating_mul(def.step.max(1)));
        self.params.set_param(param, next);
        // Dependent controls may appear/disappear: keep focus on the same
        // control when it is still shown.
        if let Some(idx) = focused.and_then(|f| self.controls().iter().position(|c| c.param == f)) {
            self.active_control = idx;
        }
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

    #[test]
    fn chip_category_pages_and_dependent_controls() {
        let mut st = SoundLabState::new(0);
        st.cycle_category(-1);
        assert_eq!(st.model(), SoundModel::Chip);
        assert_eq!(st.preset_index, synth::CHIP_PRESET_START);
        st.cycle_category(1);
        assert_eq!(st.model(), SoundModel::Synth);
        st.select_category(SoundModel::Chip);
        // NES pulse: TONE, ENV and MOD pages (no SID filter page).
        assert_eq!(st.pages(), vec![0, 1, 3]);
        st.select_page(3);
        assert_eq!(st.active_page(), 3);
        let arp_idx = st.active_control;
        assert_eq!(st.controls()[arp_idx].param, SoundParam::Arp);
        // Turning the arpeggio on reveals Arp Speed right after it.
        let n = st.controls().len();
        st.step_active(1);
        assert_eq!(st.controls().len(), n + 1);
        assert_eq!(st.active_control, arp_idx);
        assert_eq!(st.controls()[arp_idx + 1].param, SoundParam::ArpSpeed);
        // Switching to the SID adds the FILTER page.
        st.select_page(0);
        st.step_param(SoundParam::Chip, 1);
        assert_eq!(st.params.chip.chip, crate::chipsynth::CHIP_SID);
        assert_eq!(st.pages(), vec![0, 1, 2, 3]);
        assert_eq!(st.active_control, 0);
    }
}
