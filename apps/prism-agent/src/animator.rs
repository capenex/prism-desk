//! 应用级按需弹簧动效控制器（复用 `prism_kit::motion::SpringValue`，静止 0.000% CPU）

use prism_kit::motion::SpringValue;

pub const INSPECTOR_EXPANDED_WIDTH: f32 = 296.0;

/// Prism Coder 应用级弹簧集合：右侧栏宽度 + 外观浮窗进出 + 新消息气泡上浮入场
#[derive(Debug, Clone, Copy)]
pub struct AgentAnimator {
    pub inspector_width: SpringValue,
    pub popover_progress: SpringValue,
    pub newest_msg_offset: SpringValue,
}

impl Default for AgentAnimator {
    fn default() -> Self {
        Self {
            inspector_width: SpringValue::panel(INSPECTOR_EXPANDED_WIDTH),
            popover_progress: SpringValue::popover(0.0),
            newest_msg_offset: SpringValue::entrance(0.0),
        }
    }
}

impl AgentAnimator {
    pub fn set_inspector_open(&mut self, open: bool) {
        self.inspector_width
            .set_target(if open { INSPECTOR_EXPANDED_WIDTH } else { 0.0 });
    }

    pub fn snap_inspector_open(&mut self, open: bool) {
        self.inspector_width
            .snap_to(if open { INSPECTOR_EXPANDED_WIDTH } else { 0.0 });
    }

    pub fn set_popover_open(&mut self, open: bool) {
        self.popover_progress.set_target(if open { 1.0 } else { 0.0 });
    }

    pub fn snap_popover_open(&mut self, open: bool) {
        self.popover_progress.snap_to(if open { 1.0 } else { 0.0 });
    }

    pub fn trigger_new_message_entrance(&mut self) {
        self.newest_msg_offset.pulse_from(26.0, 0.0);
    }

    pub fn inspector_visible(&self) -> bool {
        self.inspector_width.value() >= 1.0
    }

    pub fn inspector_width_px(&self) -> f32 {
        self.inspector_width
            .value()
            .clamp(0.0, INSPECTOR_EXPANDED_WIDTH)
    }

    pub fn popover_visible(&self) -> bool {
        self.popover_progress.value() > 0.02
    }

    pub fn popover_t(&self) -> f32 {
        self.popover_progress.value().clamp(0.0, 1.0)
    }

    pub fn newest_msg_offset_px(&self) -> f32 {
        self.newest_msg_offset.value().max(0.0)
    }

    pub fn advance(&mut self, dt_secs: f32) -> bool {
        let a = self.inspector_width.advance(dt_secs);
        let b = self.popover_progress.advance(dt_secs);
        let c = self.newest_msg_offset.advance(dt_secs);
        a || b || c
    }

    pub fn is_active(&self) -> bool {
        self.inspector_width.is_active()
            || self.popover_progress.is_active()
            || self.newest_msg_offset.is_active()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critically_damped_springs_converge_and_stop_animation_pump() {
        let mut anim = AgentAnimator::default();
        assert!(!anim.is_active() && anim.inspector_visible());
        anim.set_inspector_open(false);
        anim.set_popover_open(true);
        anim.trigger_new_message_entrance();
        assert!(anim.is_active());
        for _ in 0..160 {
            anim.advance(0.008);
        }
        assert!(!anim.is_active() && !anim.inspector_visible());
        assert_eq!(anim.inspector_width_px(), 0.0);
        assert_eq!(anim.popover_t(), 1.0);
        assert_eq!(anim.newest_msg_offset_px(), 0.0);
    }
}
