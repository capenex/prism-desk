//! 原语 1：Div（Flex 容器 + 圆角/描边/柔和阴影/渐变背景 + 局部鼠标穿透开关 + 事件）

use crate::context::WidgetId;
use crate::primitives::{Align, Axis, Element, Justify, LayoutBoxStyle};
use prism_math::{Color, Corners, Edges, LogicalPx};
use prism_platform_win32::CursorIcon;
use prism_renderer_d3d11::{MaterialId, OffscreenSurfaceId, WidgetFxMode};

/// 可插拔 GPU 材质卡带挂载配置（L2 纯数据声明，零 D3D11 依赖）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialAttachment {
    pub id: MaterialId,
    pub uniforms: [[f32; 4]; 4],
    pub needs_live_backdrop: bool,
    pub padding_logical: f32,
    pub offscreen_t3: Option<OffscreenSurfaceId>,
    pub offscreen_t4: Option<OffscreenSurfaceId>,
}

impl MaterialAttachment {
    #[inline]
    pub const fn new(id: MaterialId) -> Self {
        Self {
            id,
            uniforms: [[0.0; 4]; 4],
            needs_live_backdrop: false,
            padding_logical: 0.0,
            offscreen_t3: None,
            offscreen_t4: None,
        }
    }

    #[inline]
    pub const fn from_name(name: &str) -> Self {
        Self::new(MaterialId::from_name(name))
    }

    #[inline]
    pub const fn uniform0(mut self, v: [f32; 4]) -> Self {
        self.uniforms[0] = v;
        self
    }

    #[inline]
    pub const fn uniform1(mut self, v: [f32; 4]) -> Self {
        self.uniforms[1] = v;
        self
    }

    #[inline]
    pub const fn uniform2(mut self, v: [f32; 4]) -> Self {
        self.uniforms[2] = v;
        self
    }

    #[inline]
    pub const fn uniform3(mut self, v: [f32; 4]) -> Self {
        self.uniforms[3] = v;
        self
    }

    #[inline]
    pub const fn live_backdrop(mut self, enabled: bool) -> Self {
        self.needs_live_backdrop = enabled;
        self
    }

    #[inline]
    pub const fn padding(mut self, logical_px: f32) -> Self {
        self.padding_logical = logical_px;
        self
    }

    #[inline]
    pub const fn with_offscreen(mut self, id: OffscreenSurfaceId) -> Self {
        self.offscreen_t3 = Some(id);
        self
    }

    #[inline]
    pub const fn with_offscreen_2(mut self, id: OffscreenSurfaceId) -> Self {
        self.offscreen_t4 = Some(id);
        self
    }
}

#[derive(Clone)]
pub struct Div {
    pub id: Option<WidgetId>,
    pub layout: LayoutBoxStyle,
    pub bg_top: Option<Color>,
    pub bg_bottom: Option<Color>,
    pub corners: Corners<LogicalPx>,
    pub border_width: LogicalPx,
    pub border_color: Color,
    pub shadow_blur: LogicalPx,
    pub shadow_offset_y: LogicalPx,
    pub shadow_color: Color,
    /// 纯 GPU 毛玻璃背景模糊采样强度（`0.0` 关闭，`0.01..=1.0` 开启）
    pub glass_strength: f32,
    /// 方向性 1px 玻璃高光描边强度（`0.0..=1.0`，上缘亮面、底部柔隐）
    pub specular_rim: f32,
    /// 鼠标追光玻璃微反光强度（`0.0..=1.0`，复用 `glass_params.w`，0 额外 DrawCall）
    pub hover_sheen: f32,
    /// 液态玻璃凸透镜折射、色散与双极菲涅尔高光环强度（`0.0` 关闭，`0.01..=1.0` 开启）
    pub liquid_lens: f32,
    /// 开启后该容器作为 Smooth-Min 多水滴隐式并集液桥渲染舞台（复用 `cbuffer MetaballFieldCb`）
    pub liquid_metaball_stage: bool,
    /// 开启后该容器作为 3D Rosensweig 磁尖刺液态水银磁流体舞台（复用 `cbuffer MetaballFieldCb`）
    pub ferrofluid_stage: bool,
    /// 组件级纯 GPU 特效模式（磁流体 / 极光绕边光束 / 宣纸纤维墨晕 / 朱砂石印）
    pub widget_fx: WidgetFxMode,
    /// 可插拔自定义材质卡带槽挂载（为空时 0 额外 DrawCall）
    pub material: Option<MaterialAttachment>,
    /// 零重排合成不透明度（`0.0..=1.0`，级联作用于本节点与整棵子树全部原语）
    pub opacity: f32,
    /// 零重排视觉平移偏移（逻辑像素 `(dx, dy)`，不影响 Taffy 布局与排版缓存）
    pub visual_offset: (f32, f32),
    /// 零重排中心视觉缩放因子（`0.01..=4.0`，围绕自身逻辑盒中心缩放，不影响 Taffy 布局）
    pub visual_scale: f32,
    pub clip_children: bool,
    pub cursor: CursorIcon,
    pub action_tag: Option<u32>,
    pub drag_tag: Option<u32>,
    /// 显式开启后参与 `Tab`/`Shift+Tab` 键盘焦点环并在键盘聚焦时绘制外轮廓焦点环（默认 `false`）
    pub focusable: bool,
    /// 可选自定义键盘焦点环 RGBA8 压缩存储（`0` 表示默认跟随主题 `accent_primary`）
    focus_ring_rgba: u32,
    pub caption_interactive: bool,
    /// 开启后该容器成为局部鼠标穿透镂空孔洞（DirectComposition alpha=0 + Win32 HTTRANSPARENT）
    pub passthrough_hole: bool,
    pub immune_to_punch_hole: bool,
    pub children: Vec<Element>,
}

impl Default for Div {
    fn default() -> Self {
        Self::new()
    }
}

impl Div {
    pub fn new() -> Self {
        Self {
            id: None,
            layout: LayoutBoxStyle::default(),
            bg_top: None,
            bg_bottom: None,
            corners: Corners::<LogicalPx>::ZERO,
            border_width: LogicalPx::ZERO,
            border_color: Color::TRANSPARENT,
            shadow_blur: LogicalPx::ZERO,
            shadow_offset_y: LogicalPx::ZERO,
            shadow_color: Color::TRANSPARENT,
            glass_strength: 0.0,
            specular_rim: 0.0,
            hover_sheen: 0.0,
            liquid_lens: 0.0,
            liquid_metaball_stage: false,
            ferrofluid_stage: false,
            widget_fx: WidgetFxMode::None,
            material: None,
            opacity: 1.0,
            visual_offset: (0.0, 0.0),
            visual_scale: 1.0,
            clip_children: false,
            cursor: CursorIcon::Default,
            action_tag: None,
            drag_tag: None,
            focusable: false,
            focus_ring_rgba: 0,
            caption_interactive: false,
            passthrough_hole: false,
            immune_to_punch_hole: false,
            children: Vec::new(),
        }
    }

    pub fn row() -> Self {
        Self::new().direction(Axis::Row)
    }

    pub fn col() -> Self {
        Self::new().direction(Axis::Column)
    }

    pub fn id(mut self, id: WidgetId) -> Self {
        self.id = Some(id);
        self
    }

    pub fn direction(mut self, dir: Axis) -> Self {
        self.layout.direction = dir;
        self
    }

    pub fn justify(mut self, j: Justify) -> Self {
        self.layout.justify = j;
        self
    }

    pub fn align(mut self, a: Align) -> Self {
        self.layout.align = a;
        self
    }

    pub fn gap(mut self, px: f32) -> Self {
        self.layout.gap = LogicalPx(px);
        self
    }

    pub fn flex_grow(mut self, g: f32) -> Self {
        self.layout.flex_grow = g;
        self
    }

    pub fn flex_shrink(mut self, s: f32) -> Self {
        self.layout.flex_shrink = s;
        self
    }

    pub fn width(mut self, px: f32) -> Self {
        self.layout.width = Some(LogicalPx(px));
        self
    }

    pub fn height(mut self, px: f32) -> Self {
        self.layout.height = Some(LogicalPx(px));
        self
    }

    pub fn width_full(mut self) -> Self {
        self.layout.width_percent = Some(1.0);
        self
    }

    pub fn height_full(mut self) -> Self {
        self.layout.height_percent = Some(1.0);
        self
    }

    pub fn min_width(mut self, px: f32) -> Self {
        self.layout.min_width = Some(LogicalPx(px));
        self
    }

    pub fn min_height(mut self, px: f32) -> Self {
        self.layout.min_height = Some(LogicalPx(px));
        self
    }

    pub fn padding(mut self, edges: Edges<LogicalPx>) -> Self {
        self.layout.padding = edges;
        self
    }

    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.layout.padding = Edges::xy_px(x, y);
        self
    }

    pub fn padding_all(mut self, p: f32) -> Self {
        self.layout.padding = Edges::all_px(p);
        self
    }

    pub fn bg(mut self, c: Color) -> Self {
        self.bg_top = Some(c);
        self.bg_bottom = Some(c);
        self
    }

    pub fn bg_gradient(mut self, top: Color, bottom: Color) -> Self {
        self.bg_top = Some(top);
        self.bg_bottom = Some(bottom);
        self
    }

    pub fn radius(mut self, r: f32) -> Self {
        self.corners = Corners::all_px(r);
        self
    }

    pub fn corners(mut self, c: Corners<LogicalPx>) -> Self {
        self.corners = c;
        self
    }

    pub fn border(mut self, width_px: f32, color: Color) -> Self {
        self.border_width = LogicalPx(width_px);
        self.border_color = color;
        self
    }

    pub fn shadow(mut self, blur_px: f32, offset_y_px: f32, color: Color) -> Self {
        self.shadow_blur = LogicalPx(blur_px);
        self.shadow_offset_y = LogicalPx(offset_y_px);
        self.shadow_color = color;
        self
    }

    pub fn backdrop_glass(mut self, strength: f32) -> Self {
        self.glass_strength = strength.clamp(0.0, 1.0);
        self
    }

    pub fn specular_rim(mut self, strength: f32) -> Self {
        self.specular_rim = strength.clamp(0.0, 1.0);
        self
    }

    pub fn hover_sheen(mut self, strength: f32) -> Self {
        self.hover_sheen = strength.clamp(0.0, 1.0);
        self
    }

    pub fn liquid_lens(mut self, strength: f32) -> Self {
        self.liquid_lens = strength.clamp(0.0, 1.0);
        self
    }

    pub fn liquid_metaball_stage(mut self, enabled: bool) -> Self {
        self.liquid_metaball_stage = enabled;
        self
    }

    pub fn ferrofluid_stage(mut self, enabled: bool) -> Self {
        self.ferrofluid_stage = enabled;
        self
    }

    pub fn widget_fx(mut self, mode: WidgetFxMode) -> Self {
        self.widget_fx = mode;
        self
    }

    pub fn material(mut self, attachment: MaterialAttachment) -> Self {
        self.material = Some(attachment);
        self
    }

    pub fn opacity(mut self, alpha: f32) -> Self {
        self.opacity = alpha.clamp(0.0, 1.0);
        self
    }

    pub fn visual_offset(mut self, dx: f32, dy: f32) -> Self {
        self.visual_offset = (dx, dy);
        self
    }

    pub fn visual_scale(mut self, scale: f32) -> Self {
        self.visual_scale = scale.clamp(0.01, 4.0);
        self
    }

    pub fn clip(mut self) -> Self {
        self.clip_children = true;
        self
    }

    pub fn cursor(mut self, icon: CursorIcon) -> Self {
        self.cursor = icon;
        self
    }

    pub fn on_click(mut self, id: WidgetId, action_tag: u32) -> Self {
        self.id = Some(id);
        self.action_tag = Some(action_tag);
        if self.cursor == CursorIcon::Default {
            self.cursor = CursorIcon::Pointer;
        }
        self
    }

    /// 绑定指针拖拽捕获：按下立即触发 `DragPhase::Start`，移动持续触发 `Move`，松手触发 `End`。
    pub fn on_drag(mut self, id: WidgetId, drag_tag: u32) -> Self {
        self.id = Some(id);
        self.drag_tag = Some(drag_tag);
        if self.cursor == CursorIcon::Default {
            self.cursor = CursorIcon::Grab;
        }
        self
    }

    /// 声明该容器是否纳入 `Tab`/`Shift+Tab` 键盘焦点环并支持 `Enter`/`Space` 激活
    pub fn focusable(mut self, enabled: bool) -> Self {
        self.focusable = enabled;
        self
    }

    /// 覆盖键盘焦点环配色（未设置时自动使用主题 `accent_primary`）
    pub fn focus_ring_color(mut self, color: Color) -> Self {
        let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.focus_ring_rgba = u32::from_be_bytes([
            to_u8(color.r),
            to_u8(color.g),
            to_u8(color.b),
            to_u8(color.a).max(1),
        ]);
        self
    }

    /// 读取自定义键盘焦点环配色（若未覆盖返回 `None`）
    #[inline]
    pub fn resolved_focus_ring_color(&self) -> Option<Color> {
        if self.focus_ring_rgba == 0 {
            return None;
        }
        let [r, g, b, a] = self.focus_ring_rgba.to_be_bytes();
        Some(Color::from_rgba8(r, g, b, a))
    }

    pub fn caption_interactive(mut self) -> Self {
        self.caption_interactive = true;
        self
    }

    pub fn passthrough_hole(mut self, enabled: bool) -> Self {
        self.passthrough_hole = enabled;
        self
    }

    pub fn immune_to_punch_hole(mut self, immune: bool) -> Self {
        self.immune_to_punch_hole = immune;
        self
    }

    pub fn child(mut self, el: impl Into<Element>) -> Self {
        self.children.push(el.into());
        self
    }

    pub fn children_iter(mut self, iter: impl IntoIterator<Item = Element>) -> Self {
        self.children.extend(iter);
        self
    }
}

impl From<Div> for Element {
    fn from(d: Div) -> Self {
        Element::Div(d)
    }
}
