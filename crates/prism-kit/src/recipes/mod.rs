//! L3 高颜值标准化 UI 组件配方（100% 由六大冻结原语组合，零底层特权）

pub mod appearance;
mod appearance_tuning;
pub mod chat;
pub mod composer;
pub mod controls;
pub mod liquid_glass;
pub mod splitter;

pub use appearance::{
    appearance_popover, appearance_popover_sliding, appearance_popover_tabbed, AppearanceActions,
    AppearanceEvent, AppearanceTab,
};
pub use chat::{
    agent_bubble, agent_bubble_corners, agent_markdown_body, syntax_code_block,
    syntax_code_block_with_hover, user_bubble, user_bubble_corners, CodeBlockProps,
};
pub use composer::{prompt_composer, ComposerProps};
pub use controls::{
    ghost_button, ghost_icon_button, primary_button, search_input, secondary_button,
    segmented_tabs, segmented_tabs_sliding, sidebar_file_row, sidebar_file_row_with_hover, TabItem,
};
pub use liquid_glass::{
    liquid_glass_button, liquid_glass_button_with_motion, liquid_glass_button_with_state,
    liquid_glass_droplet, liquid_glass_icon_button, liquid_glass_pill_bar, LiquidGlassMotion,
    LiquidGlassPillItem, LiquidGlassPreviewState, LiquidGlassSize, LiquidGlassVariant,
    LIQUID_JELLY_SPRING,
};
pub use splitter::{splitter_handle, SplitterAxis, SplitterState};
