pub mod audio_loopback;
#[allow(clippy::chunks_exact_to_as_chunks)]
pub mod clipboard;
pub mod drop_target;
pub mod event;
pub mod hit_test;
pub mod hotkey;
pub mod ime;
pub mod placement;
pub mod stage2_contract;
pub mod system_io;
pub mod tray;
pub mod window;

pub use audio_loopback::{
    analyze_pcm_window, band_center_frequencies, AudioSpectrumSnapshot, WasapiLoopbackCapture,
};
pub use clipboard::{read_clipboard, write_clipboard, ClipboardError, ClipboardSession};
pub use drop_target::{DropTargetError, OleScopeGuard, WindowDropTarget, WM_PRISM_DROP_NOTIFY};
pub use event::{
    CursorIcon, FrameSchedule, HitTestRegions, KeyCode, Modifiers, MouseButton, PlatformEvent,
    RawWindowHandle, WindowCommand, WindowEvent,
};
pub use hotkey::{decode_wm_hotkey, GlobalHotkeyRegistry, HotkeyError};
pub use placement::{
    apply_window_placement, capture_window_placement, decode_placement, encode_placement,
    enumerate_monitor_work_areas, load_placement_file, sanitize_and_clamp_placement,
    save_placement_file, MonitorWorkArea, PlacementError,
};
pub use stage2_contract::{
    ClipboardPayload, DropFilesEvent, GlobalHotkeySpec, HotkeyEvent, HotkeyModifiers,
    TrayEvent, TrayIconSpec, TrayMenuItem, WindowPlacementState,
};
pub use system_io::{
    get_clipboard_text, probe_webview2_runtime, set_clipboard_text, WakeHandle, WebView2RuntimeInfo,
};
pub use tray::{
    decode_tray_lparam, query_cursor_screen_coords, translate_tray_message, TrayError,
    TrayIconHost, TrayInteraction, WM_PRISM_TRAY,
};
pub use window::{
    enable_per_monitor_v2_dpi, install_crash_hook, log_diagnostic_error, query_system_theme,
    run_window_loop, FrameOutput, SystemThemeInfo, WindowConfig,
};
