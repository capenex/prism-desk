use windows::Win32::Foundation::{HANDLE, HWND, POINTL};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, RevokeDragDrop, DROPEFFECT, DROPEFFECT_COPY,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::{DragQueryFileW, Shell_NotifyIconW, HDROP, NOTIFYICONDATAW};
use windows_core::{implement, Ref, Result};

#[implement(IDropTarget)]
struct ProbeDropTarget;

impl IDropTarget_Impl for ProbeDropTarget_Impl {
    fn DragEnter(
        &self,
        _pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> Result<()> {
        if !pdweffect.is_null() {
            unsafe { *pdweffect = DROPEFFECT_COPY };
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> Result<()> {
        if !pdweffect.is_null() {
            unsafe { *pdweffect = DROPEFFECT_COPY };
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        Ok(())
    }

    fn Drop(
        &self,
        _pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> Result<()> {
        if !pdweffect.is_null() {
            unsafe { *pdweffect = DROPEFFECT_COPY };
        }
        Ok(())
    }
}

#[test]
fn probe_stage2_win32_apis_exist() {
    let target: IDropTarget = ProbeDropTarget.into();
    let _ = target;
    let _f1: unsafe fn(
        windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE,
        *const NOTIFYICONDATAW,
    ) -> windows_core::BOOL = Shell_NotifyIconW;
    let _f2: unsafe fn(
        Option<HWND>,
        i32,
        windows::Win32::UI::Input::KeyboardAndMouse::HOT_KEY_MODIFIERS,
        u32,
    ) -> Result<()> = RegisterHotKey;
    let _f3: unsafe fn(Option<HWND>, i32) -> Result<()> = UnregisterHotKey;
    let _f4: unsafe fn(Option<HWND>) -> Result<()> = OpenClipboard;
    let _f5: unsafe fn() -> Result<()> = CloseClipboard;
    let _f6: unsafe fn(u32) -> Result<HANDLE> = GetClipboardData;
    let _f7: unsafe fn(u32, Option<HANDLE>) -> Result<HANDLE> = SetClipboardData;
    let _f8 = RegisterDragDrop::<&IDropTarget>;
    let _f9: unsafe fn(HWND) -> Result<()> = RevokeDragDrop;
    let _f10: unsafe fn(HDROP, u32, Option<&mut [u16]>) -> u32 = DragQueryFileW;
}
