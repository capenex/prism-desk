//! Stage 2 OLE 文件拖放目标模块：基于 `#[windows_core::implement(IDropTarget)]`、按需 `OleInitialize` RAII 守卫、
//! `RegisterDragDrop` / `RevokeDragDrop` 与 `DragQueryFileW`，通过零重入风险队列（`try_borrow_mut`）输出 `DropFilesEvent`。
//!
//! 严守铁律 8：仅单向下探引用 `stage2_contract`、`prism_math` 与 `windows`，零兄弟叶模块耦合，非测试代码 0 `unwrap`/`expect`。

use crate::stage2_contract::DropFilesEvent;
use core::cell::Cell;
use core::fmt;
use prism_math::{LogicalPx, PhysicalPx, Point, ScaleFactor};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, POINTL, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{
    IDataObject, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, OleInitialize, OleUninitialize, RegisterDragDrop,
    ReleaseStgMedium, RevokeDragDrop, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows_core::{implement, Ref, Result as WinResult};

/// 供主窗口消息循环唤醒并拉取拖入文件事件的自定义通知消息（错开 `WM_PRISM_WAKE` 与 `WM_PRISM_TRAY`）
pub const WM_PRISM_DROP_NOTIFY: u32 = WM_APP + 44;

const CF_HDROP_FORMAT: u16 = 15;
const DEFAULT_DPI: u32 = 96;
const MAX_BUFFERED_DROP_EVENTS: usize = 64;

/// OLE 拖放注册与运行期错误
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropTargetError {
    InvalidWindowHandle,
    OleInitFailed(String),
    RegisterFailed(String),
}

impl fmt::Display for DropTargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWindowHandle => write!(f, "drop target HWND is null"),
            Self::OleInitFailed(msg) => write!(f, "OleInitialize failed: {msg}"),
            Self::RegisterFailed(msg) => write!(f, "RegisterDragDrop failed: {msg}"),
        }
    }
}

impl std::error::Error for DropTargetError {}

thread_local! {
    /// 线程级中转队列：供 `WndProc` 极薄钩子通过 `try_borrow_mut` 无重入提取为 `PlatformEvent::DropFiles`
    static THREAD_DROP_QUEUE: RefCell<VecDeque<(isize, DropFilesEvent)>> =
        const { RefCell::new(VecDeque::new()) };
}

/// 按需 `OleInitialize` 作用域守卫：成功（`S_OK` 或 `S_FALSE`）时引用计数 +1，`Drop` 时平衡调用 `OleUninitialize`
pub struct OleScopeGuard {
    active: bool,
}

impl OleScopeGuard {
    pub fn acquire() -> Result<Self, DropTargetError> {
        unsafe {
            OleInitialize(None).map_err(|e| DropTargetError::OleInitFailed(e.to_string()))?;
        }
        Ok(Self { active: true })
    }
}

impl Drop for OleScopeGuard {
    fn drop(&mut self) {
        if self.active {
            unsafe {
                OleUninitialize();
            }
            self.active = false;
        }
    }
}

/// `STGMEDIUM` 自动释放守卫：确保无论路径提取分支如何返回都必调 `ReleaseStgMedium`
struct StgMediumGuard(STGMEDIUM);

impl Drop for StgMediumGuard {
    fn drop(&mut self) {
        unsafe {
            ReleaseStgMedium(&mut self.0);
        }
    }
}

#[inline]
fn make_hdrop_formatetc() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP_FORMAT,
        ptd: core::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

/// 向有界队列无重入推入事件：若 `RefCell` 正被外层借用，静默跳过绝不触发重入 Panic
fn push_bounded_nonblocking<T>(cell: &RefCell<VecDeque<T>>, item: T) -> bool {
    if let Ok(mut q) = cell.try_borrow_mut() {
        if q.len() >= MAX_BUFFERED_DROP_EVENTS {
            let _ = q.pop_front();
        }
        q.push_back(item);
        true
    } else {
        false
    }
}

/// 从 `HDROP` 句柄提取所有拖入文件的宽字符完整路径
pub fn extract_paths_from_hdrop(hdrop: HDROP) -> Vec<PathBuf> {
    if hdrop.0.is_null() {
        return Vec::new();
    }
    let count = unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, None) };
    let mut paths = Vec::with_capacity(count as usize);
    for index in 0..count {
        let len_u16 = unsafe { DragQueryFileW(hdrop, index, None) } as usize;
        let mut wide = vec![0u16; len_u16.saturating_add(1)];
        let copied = unsafe { DragQueryFileW(hdrop, index, Some(&mut wide)) } as usize;
        if copied > 0 && copied <= wide.len() {
            let os_str = OsString::from_wide(&wide[..copied]);
            paths.push(PathBuf::from(os_str));
        }
    }
    paths
}

/// 物理客户区坐标按指定 DPI 转换为逻辑客户区坐标（纯函数）
#[inline]
pub fn client_physical_to_logical(client_x: i32, client_y: i32, dpi: u32) -> Point<LogicalPx> {
    let safe_dpi = if dpi >= 48 { dpi } else { DEFAULT_DPI };
    let scale = ScaleFactor::from_dpi(safe_dpi);
    Point::new(PhysicalPx(client_x as f32), PhysicalPx(client_y as f32)).to_logical(scale)
}

/// 将 OLE `IDropTarget` 传入的屏幕物理坐标 `POINTL` 转换为目标窗口内的 `Point<LogicalPx>`
fn ole_screen_pt_to_window_logical(hwnd: HWND, pt: &POINTL) -> Point<LogicalPx> {
    let mut client_pt = POINT { x: pt.x, y: pt.y };
    let _ = unsafe { ScreenToClient(hwnd, &mut client_pt) };
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    client_physical_to_logical(client_pt.x, client_pt.y, dpi)
}

#[implement(IDropTarget)]
struct PrismComDropTarget {
    hwnd_raw: isize,
    accepts_current_drag: Cell<bool>,
    local_queue: Rc<RefCell<VecDeque<DropFilesEvent>>>,
}

impl PrismComDropTarget {
    fn write_effect(pdweffect: *mut DROPEFFECT, accept: bool) {
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = if accept {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
    }

    fn probe_has_hdrop(pdataobj: &Ref<IDataObject>) -> bool {
        let Some(obj) = pdataobj.as_ref() else {
            return false;
        };
        let fmt = make_hdrop_formatetc();
        unsafe { obj.QueryGetData(&fmt) }.is_ok()
    }
}

impl IDropTarget_Impl for PrismComDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        let accept = PrismComDropTarget::probe_has_hdrop(&pdataobj);
        self.accepts_current_drag.set(accept);
        PrismComDropTarget::write_effect(pdweffect, accept);
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        PrismComDropTarget::write_effect(pdweffect, self.accepts_current_drag.get());
        Ok(())
    }

    fn DragLeave(&self) -> WinResult<()> {
        self.accepts_current_drag.set(false);
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        self.accepts_current_drag.set(false);
        let Some(obj) = pdataobj.as_ref() else {
            PrismComDropTarget::write_effect(pdweffect, false);
            return Ok(());
        };

        let fmt = make_hdrop_formatetc();
        let Ok(medium) = (unsafe { obj.GetData(&fmt) }) else {
            PrismComDropTarget::write_effect(pdweffect, false);
            return Ok(());
        };
        let guard = StgMediumGuard(medium);
        let hglobal = unsafe { guard.0.u.hGlobal };
        let paths = extract_paths_from_hdrop(HDROP(hglobal.0));

        if paths.is_empty() {
            PrismComDropTarget::write_effect(pdweffect, false);
            return Ok(());
        }

        PrismComDropTarget::write_effect(pdweffect, true);

        let hwnd = HWND(self.hwnd_raw as *mut core::ffi::c_void);
        let position = ole_screen_pt_to_window_logical(hwnd, pt);
        let ev = DropFilesEvent { position, paths };

        // 1. 推入实例级无重入队列（供持有 WindowDropTarget 的调用方主动 drain）
        let _ = push_bounded_nonblocking(&self.local_queue, ev.clone());

        // 2. 推入线程级通知队列并投递异步 PostMessageW 唤醒 WaitMessage 消息泵
        let hwnd_raw = self.hwnd_raw;
        THREAD_DROP_QUEUE.with(|cell| {
            let _ = push_bounded_nonblocking(cell, (hwnd_raw, ev));
        });
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_PRISM_DROP_NOTIFY, WPARAM(0), LPARAM(0));
        }

        Ok(())
    }
}

/// 窗口级 OLE 文件拖放宿主：绑定窗口生命周期，析构时先 `RevokeDragDrop` 再按字段声明序执行 `OleUninitialize`
pub struct WindowDropTarget {
    hwnd_raw: isize,
    registered: bool,
    local_queue: Rc<RefCell<VecDeque<DropFilesEvent>>>,
    _com_target: IDropTarget,
    /// 必须位于结构体末尾：确保 `WindowDropTarget::drop` 先完成 `RevokeDragDrop`，随后才触发 `OleUninitialize`
    _ole_guard: OleScopeGuard,
}

impl WindowDropTarget {
    /// 为指定窗口初始化按需 OLE 环境并挂载 `IDropTarget`
    pub fn register(hwnd_raw: isize) -> Result<Self, DropTargetError> {
        if hwnd_raw == 0 {
            return Err(DropTargetError::InvalidWindowHandle);
        }
        let ole_guard = OleScopeGuard::acquire()?;
        let local_queue = Rc::new(RefCell::new(VecDeque::with_capacity(8)));
        let com_target: IDropTarget = PrismComDropTarget {
            hwnd_raw,
            accepts_current_drag: Cell::new(false),
            local_queue: Rc::clone(&local_queue),
        }
        .into();

        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        unsafe {
            RegisterDragDrop(hwnd, &com_target)
                .map_err(|e| DropTargetError::RegisterFailed(e.to_string()))?;
        }

        Ok(Self {
            hwnd_raw,
            registered: true,
            local_queue,
            _com_target: com_target,
            _ole_guard: ole_guard,
        })
    }

    /// 无重入风险排空当前窗口累积的拖放文件事件
    pub fn drain_events(&self) -> Vec<DropFilesEvent> {
        let mut out = Vec::new();
        if let Ok(mut q) = self.local_queue.try_borrow_mut() {
            out.extend(q.drain(..));
        }
        out
    }

    /// 主动提前解绑 `IDropTarget`
    pub fn revoke(&mut self) {
        if self.registered && self.hwnd_raw != 0 {
            let hwnd = HWND(self.hwnd_raw as *mut core::ffi::c_void);
            unsafe {
                let _ = RevokeDragDrop(hwnd);
            }
            self.registered = false;
        }
    }
}

impl Drop for WindowDropTarget {
    fn drop(&mut self) {
        self.revoke();
    }
}

/// 供 `WndProc` 响应 `WM_PRISM_DROP_NOTIFY` 时无重入提取属于指定窗口的所有 `DropFilesEvent`
pub fn drain_window_drop_events(hwnd_raw: isize, out: &mut Vec<DropFilesEvent>) {
    THREAD_DROP_QUEUE.with(|cell| {
        if let Ok(mut q) = cell.try_borrow_mut() {
            let mut remaining = VecDeque::with_capacity(q.len());
            while let Some((owner, ev)) = q.pop_front() {
                if owner == hwnd_raw {
                    out.push(ev);
                } else {
                    remaining.push_back((owner, ev));
                }
            }
            *q = remaining;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::GlobalFree;
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP, WINDOW_EX_STYLE};

    #[test]
    fn reentrancy_safe_queue_and_dpi_coordinate_mapping() {
        // 125% DPI (120): (250, 125) physical -> (200.0, 100.0) logical
        let pt = client_physical_to_logical(250, 125, 120);
        assert_eq!(pt, Point::new(LogicalPx(200.0), LogicalPx(100.0)));

        // Simulate active immutable borrow during nested callback: push must return false & NEVER panic!
        let cell: RefCell<VecDeque<DropFilesEvent>> = RefCell::new(VecDeque::new());
        {
            let _held_borrow = cell.borrow();
            let ok = push_bounded_nonblocking(
                &cell,
                DropFilesEvent {
                    position: pt,
                    paths: vec![PathBuf::from(r"C:\demo.txt")],
                },
            );
            assert!(!ok);
        }

        // Once borrow is released, push & drain succeed cleanly
        let ok = push_bounded_nonblocking(
            &cell,
            DropFilesEvent {
                position: pt,
                paths: vec![PathBuf::from(r"C:\demo.txt")],
            },
        );
        assert!(ok);
        assert_eq!(cell.borrow_mut().pop_front().unwrap().paths.len(), 1);
    }

    #[test]
    fn extract_paths_from_synthetic_hdrop_memory() {
        let p1 = PathBuf::from(r"E:\prism\测试文档.md");
        let p2 = PathBuf::from(r"D:\assets\icon_🚀.png");
        let mut wide: Vec<u16> = Vec::new();
        for p in [&p1, &p2] {
            wide.extend(p.as_os_str().encode_wide());
            wide.push(0);
        }
        wide.push(0);

        let total_bytes = 20 + wide.len() * 2;
        let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, total_bytes) }.unwrap();
        unsafe {
            let ptr = GlobalLock(hmem) as *mut u8;
            core::ptr::write_bytes(ptr, 0, total_bytes);
            core::ptr::copy_nonoverlapping(&20u32.to_le_bytes() as *const u8, ptr, 4); // pFiles = 20
            core::ptr::copy_nonoverlapping(&1i32.to_le_bytes() as *const u8, ptr.add(16), 4); // fWide = TRUE
            core::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr.add(20), wide.len() * 2);
            let _ = GlobalUnlock(hmem);

            let extracted = extract_paths_from_hdrop(HDROP(hmem.0));
            assert_eq!(extracted, vec![p1, p2]);
            let _ = GlobalFree(Some(hmem));
        }
    }

    #[test]
    fn ole_register_duplicate_guard_and_drop_revoke_lifecycle() {
        assert!(matches!(
            WindowDropTarget::register(0),
            Err(DropTargetError::InvalidWindowHandle)
        ));

        let class_w: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let title_w: Vec<u16> = "PrismDropProbe\0".encode_utf16().collect();
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_POPUP,
                0,
                0,
                64,
                64,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        };

        {
            let dt1 = WindowDropTarget::register(hwnd.0 as isize).unwrap();
            assert!(dt1.drain_events().is_empty());
            // Duplicate RegisterDragDrop on same HWND must fail cleanly without panic
            assert!(matches!(
                WindowDropTarget::register(hwnd.0 as isize),
                Err(DropTargetError::RegisterFailed(_))
            ));
            // dt1 drops here -> RevokeDragDrop BEFORE OleUninitialize!
        }

        // Re-registering on the same HWND after Drop must succeed, proving RevokeDragDrop ran!
        let dt2 = WindowDropTarget::register(hwnd.0 as isize);
        assert!(dt2.is_ok());
        drop(dt2);

        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}
