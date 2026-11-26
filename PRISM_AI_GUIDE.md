# PRISM_AI_GUIDE.md — Portable AI Coding Guide for Prism-Desk

> Feed this document into Claude Code, Cursor, Antigravity, Windsurf, or any coding agent when building Windows desktop applications with **Prism-Desk**.

---

## 1. Core Philosophy & Architecture Rules

**Prism-Desk** is an AI-first, pure-GPU native Windows UI framework (`Direct3D 11 + DirectWrite + DirectComposition + Taffy`).

- **Explicit over implicit**: Never look for CSS cascade, implicit reactivity, or hidden global state. Every layout box, color, spacing, action tag, and widget ID is passed explicitly.
- **Six frozen core primitives**: Every UI is built strictly from `Div`, `Text`, `TextInput`, `VirtualList`, `ImageSvg`, and `ShaderCanvas`.
- **Zero third-party DLLs & 0.0% idle CPU**:
  - Release binaries must have **0** `d3dcompiler_47.dll`, **0** `shcore.dll`, and **0** `comdlg32.dll` imports.
  - Only return `true` from `PrismApplication::needs_animation_frame()` while active animations/shaders are running; returning `false` parks the Win32 loop on `WaitMessage` (`0.0%` CPU).
- **Strict Rust hygiene**: Zero `.unwrap()` in non-test code; keep source files modular and concise (`<= 450` lines target).

---

## 2. Project Setup (`Cargo.toml` + `build.rs`)

Use the unified facade crate `prism-desk` and zero-dependency manifest helper `prism-build`:

```toml
[dependencies]
prism-desk = { git = "https://github.com/capenex/prism-desk", branch = "main" }
# Optional features: features = ["typst"], features = ["webview"], or features = ["full"]

[build-dependencies]
prism-build = { git = "https://github.com/capenex/prism-desk", branch = "main" }

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

In `build.rs` (embeds PerMonitorV2 Windows 10/11 DPI manifest on both MSVC and MinGW GNU):

```rust
fn main() {
    prism_build::embed_windows_manifest_with_name("MyApp.Desktop");
    // Or embed a custom manifest relative to CARGO_MANIFEST_DIR:
    // prism_build::embed_custom_windows_manifest("app.manifest");
}
```

> On `x86_64-pc-windows-gnu`, `prism-build` resolves `windres` via `WINDRES` env var or `PATH`. On `x86_64-pc-windows-msvc`, it passes `/MANIFEST:EMBED` and `/MANIFESTINPUT:...` directly to the linker.

---

## 3. Application Lifecycle & `prism_desk::prelude::*`

Start every UI module with `use prism_desk::prelude::*;` and `#![windows_subsystem = "windows"]` in `src/main.rs`.

```rust
use prism_desk::prelude::*;

const ACT_INC: u32 = 1;
const ACT_CLOSE: u32 = 2;

struct MyApp {
    count: i32,
}

impl PrismApplication for MyApp {
    fn on_init(&mut self, _ctx: &mut UiContext, _wake: WakeHandle) {}

    fn on_event(&mut self, _event: &AppEvent, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {}

    fn on_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        for act in actions {
            match act.action_tag {
                ACT_INC => self.count += 1,
                ACT_CLOSE => sink.window_commands.push(WindowCommand::Close),
                _ => {}
            }
        }
        let _ = ctx;
    }

    fn on_tick(&mut self, _dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {}

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        let pal = ctx.palette();
        col()
            .width_full()
            .height_full()
            .bg(pal.bg_canvas)
            .padding_all(20.0)
            .gap(12.0)
            .child(
                surface_card(&pal)
                    .child(Text::new(format!("Count: {}", self.count)).size(20.0).bold().color(pal.text_primary))
                    .child(button(ctx, WidgetId::from_label("inc_btn"), ACT_INC, "+1", None, ButtonVariant::Primary, false)),
            )
            .child(Text::new(format!("Backend: {}", metrics.backend_label)).size(12.0).mono().color(pal.text_muted))
            .into()
    }
}
```

### Layout & Component Cheat Sheet
- **Containers**: `col()`, `row()`, `Div::new()`, `spacer()`, `divider(color, vertical)`, `overlay_at(point, child)`
- **Typography**: `Text::new(...)` is single-line by default; always chain `.wrap()` on multi-line paragraphs or `.ellipsis()` on truncated single-line labels.
- **Sizing & Flex**: `.width(f32)`, `.height(f32)`, `.width_full()`, `.height_full()`, `.flex_grow(1.0)`, `.flex_shrink(0.0)`, `.min_width(0.0)`, `.align(Align::Center)`, `.justify(Justify::SpaceBetween)`, `.gap(f32)`, `.padding_all(f32)`, `.padding_xy(x, y)`
- **Frameless Titlebar**: The top `46px` strip acts as the window drag caption automatically; interactive buttons placed inside it MUST call `.caption_interactive()` (already built into `theme_capsule_toggle`, `window_control_button`, and `button(..., caption_interactive: true)`).
- **Standard Kit Widgets**: `surface_card(&pal)`, `button(...)`, `spring_switch(...)`, `status_badge(...)`, `theme_capsule_toggle(...)`, `window_control_button(...)`, `kit_icon(...)`.
- **Themes**: `ThemeId::NordicFrost` (light) and `ThemeId::InkNight` (dark). Switch via `ctx.set_theme(ctx.active_theme_id.toggle())`.

---

## 4. Pluggable HLSL Material Cartridges

Never hardcode custom visual effects into core SDF shaders. Mount pluggable HLSL material cartridges onto any `Div` or `ShaderCanvas`:

```rust
let mat = MaterialAttachment::new(MaterialId::DEMO_HOLO)
    .uniform0([0.032, 0.052, 0.115, 0.96]) // 4 x float4 = 64B user uniforms (u0..u3)
    .uniform1([1.0, 0.85, 0.45, 1.7]);

let card = col()
    .radius(14.0)
    .padding_all(20.0)
    .material(mat)
    .child(Text::new("Holographic Card").size(16.0).bold().color(Color::WHITE));
```

For custom cartridges authored inside `prism-renderer-d3d11/shaders/materials/<name>.hlsl`, only include the prelude and implement `ps_material`:

```hlsl
#include "../material_prelude.hlsli"

float4 ps_material(MaterialPSInput inp) : SV_TARGET
{
    if (inp.aa_mask <= 0.001)
        discard;

    float t = prism_time();
    float3 rgb = lerp(u0.rgb, u1.rgb, saturate(inp.uv.x + 0.15 * sin(t)));
    return prism_finalize(float4(rgb, u0.a), inp.aa_mask);
}
```

- **Available `MaterialPSInput` fields**: `pos_px`, `local_px`, `uv`, `size_px`, `screen_uv`, `sdf_dist`, `aa_mask`.
- **Prelude helpers**: `prism_time()`, `prism_dpi_scale()`, `prism_cursor_px()`, `prism_cursor_active()`, `prism_sample_backdrop(uv)` (with `.live_backdrop(true)`), `prism_sample_blurred(uv)`, `prism_finalize(straight_linear_rgba, mask)`.
- **Live iteration**: Run Debug builds with `PRISM_SHADER_HOT_RELOAD=1`; Release builds bake precompiled `ps_4_0` DXBC bytecode with zero `d3dcompiler_47.dll` runtime dependency.

---

## 5. Optional Features (`typst` & `webview`)

- **`features = ["typst"]`** (re-exported as `prism_desk::typst`): Compile Typst markup, math equations, and structured academic layouts in-memory and render them cleanly into Prism-Desk surfaces without external CLI binaries.
- **`features = ["webview"]`** (re-exported as `prism_desk::webview`): Spawn ephemeral, isolated WebView2 windows on demand for complex HTML/rich-document escape hatches, automatically reclaiming all memory on close.

---

## 6. Headless Visual & Release Verification Gates

Always expose a `--headless-png <path>` flag in your app binary using `render_element_headless_png` (or `render_element_with_overlays_headless_png` / `render_app_headless_png`):

```rust
render_element_headless_png(
    &root,
    &mut ctx,
    1080,
    680,
    ScaleFactor::new(1.0),
    false, // set true to force WARP software rasterizer in CI
    std::path::Path::new("preview.png"),
)?;
```

Before shipping any Prism-Desk application, verify these 4 gates:

1. **Lint & Tests**: `cargo clippy -- -D warnings` and `cargo test`.
2. **Visual Inspection**: Run `--headless-png preview.png` and inspect the rendered PNG directly to verify typography legibility, alignment, contrast, and spacing.
3. **Zero Third-Party DLL Audit**: Inspect Release PE imports via `objdump -p target/release/<app>.exe` (or `dumpbin /imports`) and confirm **0** `d3dcompiler_47.dll`, **0** `shcore.dll`, and **0** `comdlg32.dll`.
4. **Idle CPU Check**: Verify stationary app CPU usage drops to `0.0%` once springs settle.
