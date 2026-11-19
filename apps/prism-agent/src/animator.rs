//! 应用级按需弹簧动效控制器（零重排进度弹簧 + 滑动药丸 Tab 弹簧，静止 0.000% CPU）

use prism_kit::motion::{SpringValue, TabSlideState};
use prism_kit::recipes::AppearanceTab;
use prism_kit::theme::GlassTier;

pub const INSPECTOR_EXPANDED_WIDTH: f32 = 340.0;

#[inline]
pub const fn glass_tier_index(tier: GlassTier) -> usize {
    match tier {
        GlassTier::Airy => 0,
        GlassTier::Balanced => 1,
        GlassTier::Frosted => 2,
    }
}

/// Prism Coder 应用级弹簧集合：右侧零重排抽屉进度 + 外观浮窗进出 + 新消息上浮 + 双滑动药丸 Tab
#[derive(Debug, Clone, Copy)]
pub struct AgentAnimator {
    pub inspector_progress: SpringValue,
    pub popover_progress: SpringValue,
    pub newest_msg_offset: SpringValue,
    pub right_tab_slide: TabSlideState,
    pub tier_tab_slide: TabSlideState,
    pub appearance_tab_slide: TabSlideState,
}

impl Default for AgentAnimator {
    fn default() -> Self {
        Self {
            inspector_progress: SpringValue::new(1.0, 380.0, 39.0, 0.008, 0.04),
            popover_progress: SpringValue::popover(0.0),
            newest_msg_offset: SpringValue::entrance(0.0),
            right_tab_slide: TabSlideState::new(0),
            tier_tab_slide: TabSlideState::new(glass_tier_index(GlassTier::Balanced)),
            appearance_tab_slide: TabSlideState::new(0),
        }
    }
}

impl AgentAnimator {
    pub fn set_inspector_open(&mut self, open: bool) {
        self.inspector_progress
            .set_target(if open { 1.0 } else { 0.0 });
    }

    pub fn snap_inspector_open(&mut self, open: bool) {
        self.inspector_progress
            .snap_to(if open { 1.0 } else { 0.0 });
    }

    pub fn set_popover_open(&mut self, open: bool) {
        self.popover_progress.set_target(if open { 1.0 } else { 0.0 });
    }

    pub fn snap_popover_open(&mut self, open: bool) {
        self.popover_progress.snap_to(if open { 1.0 } else { 0.0 });
    }

    pub fn snap_popover_progress(&mut self, progress: f32) {
        self.popover_progress.snap_to(progress.clamp(0.0, 1.0));
    }

    pub fn trigger_new_message_entrance(&mut self) {
        self.newest_msg_offset.pulse_from(26.0, 0.0);
    }

    pub fn set_right_tab_index(&mut self, index: usize) {
        self.right_tab_slide.set_index(index);
    }

    pub fn snap_right_tab_index(&mut self, index: usize) {
        self.right_tab_slide.snap_index(index);
    }

    pub fn set_tier(&mut self, tier: GlassTier) {
        self.tier_tab_slide.set_index(glass_tier_index(tier));
    }

    pub fn snap_tier(&mut self, tier: GlassTier) {
        self.tier_tab_slide.snap_index(glass_tier_index(tier));
    }

    pub fn set_appearance_tab(&mut self, tab: AppearanceTab) {
        self.appearance_tab_slide.set_index(tab.index());
    }

    pub fn snap_appearance_tab(&mut self, tab: AppearanceTab) {
        self.appearance_tab_slide.snap_index(tab.index());
    }

    /// 关闭滑出至 `<= 0.01` 时一次性移出布局，动效全程零重排
    pub fn inspector_visible(&self) -> bool {
        self.inspector_progress.value() > 0.01
    }

    pub fn inspector_t(&self) -> f32 {
        self.inspector_progress.value().clamp(0.0, 1.0)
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
        let a = self.inspector_progress.advance(dt_secs);
        let b = self.popover_progress.advance(dt_secs);
        let c = self.newest_msg_offset.advance(dt_secs);
        let d = self.right_tab_slide.advance(dt_secs);
        let e = self.tier_tab_slide.advance(dt_secs);
        let f = self.appearance_tab_slide.advance(dt_secs);
        a || b || c || d || e || f
    }

    pub fn is_active(&self) -> bool {
        self.inspector_progress.is_active()
            || self.popover_progress.is_active()
            || self.newest_msg_offset.is_active()
            || self.right_tab_slide.is_active()
            || self.tier_tab_slide.is_active()
            || self.appearance_tab_slide.is_active()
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
        anim.set_right_tab_index(1);
        anim.set_tier(GlassTier::Frosted);
        anim.trigger_new_message_entrance();
        assert!(anim.is_active());
        for _ in 0..160 {
            anim.advance(0.008);
        }
        assert!(!anim.is_active() && !anim.inspector_visible());
        assert_eq!(anim.inspector_t(), 0.0);
        assert_eq!(anim.popover_t(), 1.0);
        assert_eq!(anim.newest_msg_offset_px(), 0.0);
        assert!((anim.right_tab_slide.value() - 1.0).abs() < 1e-4);
        assert!((anim.tier_tab_slide.value() - 2.0).abs() < 1e-4);
    }
}
