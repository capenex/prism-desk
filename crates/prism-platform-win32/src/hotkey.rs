//! Stage 2 全局热键管理模块：封装 `RegisterHotKey` / `UnregisterHotKey`、Win32 ID 分配表与 `Drop` 自动全量注销。
//!
//! 严守铁律 8：仅单向下探引用 `stage2_contract` 与 `windows`，零兄弟叶模块耦合，非测试代码 0 `unwrap`/`expect`。

use crate::stage2_contract::{GlobalHotkeySpec, HotkeyEvent, HotkeyModifiers};
use core::fmt;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
};

/// Win32 应用热键合法 ID 上界（`0xC000..=0xFFFF` 由系统保留给共享 DLL 原子）
const MAX_WIN32_HOTKEY_ID: i32 = 0xBFFF;

/// 热键注册与生命周期错误
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    InvalidVirtualKey(u16),
    IdSpaceExhausted,
    NotFound(u32),
    OsRegisterFailed { id: u32, detail: String },
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidVirtualKey(vk) => {
                write!(f, "invalid virtual-key code for hotkey: 0x{vk:04X}")
            }
            Self::IdSpaceExhausted => {
                write!(f, "Win32 hotkey ID table (1..=0xBFFF) is exhausted")
            }
            Self::NotFound(id) => write!(f, "hotkey id {id} is not registered"),
            Self::OsRegisterFailed { id, detail } => {
                write!(f, "RegisterHotKey failed for id={id}: {detail}")
            }
        }
    }
}

impl std::error::Error for HotkeyError {}

#[derive(Debug, Clone, Copy)]
struct RegisteredEntry {
    win32_id: i32,
    spec: GlobalHotkeySpec,
}

thread_local! {
    /// 供窗口 `WM_HOTKEY` 极薄转发钩子无重入反查原始 `GlobalHotkeySpec`（含高 `u32` ID 映射）
    static THREAD_HOTKEY_LOOKUP: RefCell<HashMap<(isize, i32), GlobalHotkeySpec>> =
        RefCell::new(HashMap::new());
}

/// 全局热键注册器（绑定单个窗口句柄或当前线程消息队列，析构时自动注销全部热键）
pub struct GlobalHotkeyRegistry {
    hwnd_raw: Option<isize>,
    by_ext_id: HashMap<u32, RegisteredEntry>,
    win32_to_ext: HashMap<i32, u32>,
    next_alloc_id: i32,
}

impl GlobalHotkeyRegistry {
    /// 创建绑定到指定原生窗口句柄的热键管理器（`hwnd_raw == 0` 时退化为线程级消息队列热键）
    pub fn new(hwnd_raw: Option<isize>) -> Self {
        let normalized = hwnd_raw.filter(|&h| h != 0);
        Self {
            hwnd_raw: normalized,
            by_ext_id: HashMap::new(),
            win32_to_ext: HashMap::new(),
            next_alloc_id: 1,
        }
    }

    #[inline]
    fn hwnd_opt(&self) -> Option<HWND> {
        self.hwnd_raw
            .map(|raw| HWND(raw as *mut core::ffi::c_void))
    }

    #[inline]
    fn owner_key(&self) -> isize {
        self.hwnd_raw.unwrap_or(0)
    }

    /// 当前已激活的热键数量
    #[inline]
    pub fn len(&self) -> usize {
        self.by_ext_id.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.by_ext_id.is_empty()
    }

    #[inline]
    pub fn is_registered(&self, id: u32) -> bool {
        self.by_ext_id.contains_key(&id)
    }

    /// 为外部 `u32` 热键 ID 分配一个不冲突的 Win32 `1..=0xBFFF` 槽位
    fn allocate_win32_id(&mut self, ext_id: u32) -> Result<i32, HotkeyError> {
        if ext_id >= 1 && ext_id <= (MAX_WIN32_HOTKEY_ID as u32) {
            let direct = ext_id as i32;
            if !self.win32_to_ext.contains_key(&direct) {
                return Ok(direct);
            }
        }

        let total_slots = MAX_WIN32_HOTKEY_ID as usize;
        if self.win32_to_ext.len() >= total_slots {
            return Err(HotkeyError::IdSpaceExhausted);
        }

        let mut candidate = self.next_alloc_id.clamp(1, MAX_WIN32_HOTKEY_ID);
        for _ in 0..total_slots {
            if !self.win32_to_ext.contains_key(&candidate) {
                self.next_alloc_id = if candidate >= MAX_WIN32_HOTKEY_ID {
                    1
                } else {
                    candidate + 1
                };
                return Ok(candidate);
            }
            candidate = if candidate >= MAX_WIN32_HOTKEY_ID {
                1
            } else {
                candidate + 1
            };
        }

        Err(HotkeyError::IdSpaceExhausted)
    }

    /// 注册或更新一个全局热键（若同一 `spec.id` 已存在，先安全卸载旧绑定再注册新规格）
    pub fn register(&mut self, spec: GlobalHotkeySpec) -> Result<(), HotkeyError> {
        if spec.vk_code == 0 || spec.vk_code > 0x00FF {
            return Err(HotkeyError::InvalidVirtualKey(spec.vk_code));
        }

        // 若同 ID 已注册，先释放旧绑定避免残留孤儿热键
        if self.by_ext_id.contains_key(&spec.id) {
            let _ = self.unregister(spec.id);
        }

        let win32_id = self.allocate_win32_id(spec.id)?;
        let fs_modifiers = HOT_KEY_MODIFIERS(spec.modifiers.bits());
        let vk = u32::from(spec.vk_code);

        unsafe {
            RegisterHotKey(self.hwnd_opt(), win32_id, fs_modifiers, vk).map_err(|e| {
                HotkeyError::OsRegisterFailed {
                    id: spec.id,
                    detail: e.to_string(),
                }
            })?;
        }

        let entry = RegisteredEntry { win32_id, spec };
        self.by_ext_id.insert(spec.id, entry);
        self.win32_to_ext.insert(win32_id, spec.id);

        let owner = self.owner_key();
        THREAD_HOTKEY_LOOKUP.with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut() {
                map.insert((owner, win32_id), spec);
            }
        });

        Ok(())
    }

    /// 按业务 ID 注销单个全局热键
    pub fn unregister(&mut self, id: u32) -> Result<(), HotkeyError> {
        let Some(entry) = self.by_ext_id.remove(&id) else {
            return Err(HotkeyError::NotFound(id));
        };
        self.win32_to_ext.remove(&entry.win32_id);

        let owner = self.owner_key();
        THREAD_HOTKEY_LOOKUP.with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut() {
                map.remove(&(owner, entry.win32_id));
            }
        });

        unsafe {
            let _ = UnregisterHotKey(self.hwnd_opt(), entry.win32_id);
        }
        Ok(())
    }

    /// 注销当前管理器名下全部热键
    pub fn unregister_all(&mut self) {
        let hwnd_opt = self.hwnd_opt();
        let owner = self.owner_key();
        let entries: Vec<RegisteredEntry> = self.by_ext_id.drain().map(|(_, v)| v).collect();
        self.win32_to_ext.clear();

        THREAD_HOTKEY_LOOKUP.with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut() {
                for entry in &entries {
                    map.remove(&(owner, entry.win32_id));
                }
            }
        });

        for entry in entries {
            unsafe {
                let _ = UnregisterHotKey(hwnd_opt, entry.win32_id);
            }
        }
    }

    /// 实例级 `WM_HOTKEY` 精确映射（利用内部 ID 分配表还原业务 `id`）
    pub fn translate_wm_hotkey(&self, wparam_raw: usize, lparam_raw: isize) -> Option<HotkeyEvent> {
        let win32_id = i32::try_from(wparam_raw).ok()?;
        if let Some(&ext_id) = self.win32_to_ext.get(&win32_id) {
            if let Some(entry) = self.by_ext_id.get(&ext_id) {
                let (msg_mods, msg_vk) = unpack_wm_hotkey_lparam(lparam_raw);
                return Some(HotkeyEvent {
                    id: entry.spec.id,
                    modifiers: if msg_mods.is_empty() {
                        entry.spec.modifiers & !HotkeyModifiers::NO_REPEAT
                    } else {
                        msg_mods
                    },
                    vk_code: if msg_vk != 0 {
                        msg_vk
                    } else {
                        entry.spec.vk_code
                    },
                });
            }
        }
        None
    }
}

impl Drop for GlobalHotkeyRegistry {
    fn drop(&mut self) {
        self.unregister_all();
    }
}

/// 解包 `WM_HOTKEY` 的 `lParam`（低 16 位为修饰键掩码，高 16 位为虚拟键码）
#[inline]
pub fn unpack_wm_hotkey_lparam(lparam_raw: isize) -> (HotkeyModifiers, u16) {
    let bits = lparam_raw as usize;
    let low_mods = (bits & 0xFFFF) as u32;
    let high_vk = ((bits >> 16) & 0xFFFF) as u16;
    (HotkeyModifiers::from_bits_truncate(low_mods), high_vk)
}

/// 供 `WndProc` 调用的零重入 `WM_HOTKEY` 映射函数（优先查线程分配表还原高 `u32` ID，兜底直接解包消息参数）
pub fn decode_wm_hotkey(
    hwnd_raw: isize,
    wparam_raw: usize,
    lparam_raw: isize,
) -> Option<HotkeyEvent> {
    let (msg_mods, msg_vk) = unpack_wm_hotkey_lparam(lparam_raw);
    if let Ok(win32_id) = i32::try_from(wparam_raw) {
        let found = THREAD_HOTKEY_LOOKUP.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|map| {
                    map.get(&(hwnd_raw, win32_id))
                        .or_else(|| map.get(&(0, win32_id)))
                        .copied()
                })
        });
        if let Some(spec) = found {
            return Some(HotkeyEvent {
                id: spec.id,
                modifiers: if msg_mods.is_empty() {
                    spec.modifiers & !HotkeyModifiers::NO_REPEAT
                } else {
                    msg_mods
                },
                vk_code: if msg_vk != 0 { msg_vk } else { spec.vk_code },
            });
        }
    }

    let fallback_id = u32::try_from(wparam_raw).ok()?;
    if msg_vk == 0 && fallback_id == 0 {
        return None;
    }
    Some(HotkeyEvent {
        id: fallback_id,
        modifiers: msg_mods,
        vk_code: msg_vk,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpack_wm_hotkey_lparam_extracts_modifiers_and_vk() {
        // MOD_CONTROL (0x02) | MOD_SHIFT (0x04) = 0x0006, VK_SPACE (0x20) in high word
        let lparam = ((0x0020usize << 16) | 0x0006usize) as isize;
        let ev = decode_wm_hotkey(0, 7, lparam).unwrap();
        assert_eq!(ev.id, 7);
        assert_eq!(ev.modifiers, HotkeyModifiers::CTRL | HotkeyModifiers::SHIFT);
        assert_eq!(ev.vk_code, 0x20);
    }

    #[test]
    fn rejects_invalid_virtual_keys_and_missing_unregister() {
        let mut reg = GlobalHotkeyRegistry::new(None);
        assert_eq!(
            reg.register(GlobalHotkeySpec {
                id: 1,
                modifiers: HotkeyModifiers::CTRL,
                vk_code: 0,
            }),
            Err(HotkeyError::InvalidVirtualKey(0))
        );
        assert_eq!(
            reg.register(GlobalHotkeySpec {
                id: 1,
                modifiers: HotkeyModifiers::CTRL,
                vk_code: 0x01FF,
            }),
            Err(HotkeyError::InvalidVirtualKey(0x01FF))
        );
        assert_eq!(reg.unregister(404), Err(HotkeyError::NotFound(404)));
    }

    #[test]
    fn high_id_allocation_conflict_detection_and_drop_auto_unregister() {
        // Pick an unused F19..F24 combo (0x82..=0x87) with CTRL|ALT|SHIFT|NO_REPEAT
        let mods = HotkeyModifiers::CTRL
            | HotkeyModifiers::ALT
            | HotkeyModifiers::SHIFT
            | HotkeyModifiers::NO_REPEAT;
        let high_id = 0x00FA_BCDE; // Exceeds 0xBFFF, exercises Win32 ID allocation table!

        let mut chosen_vk: Option<u16> = None;
        {
            let mut reg1 = GlobalHotkeyRegistry::new(None);
            for vk in 0x82u16..=0x87u16 {
                let spec = GlobalHotkeySpec {
                    id: high_id,
                    modifiers: mods,
                    vk_code: vk,
                };
                if reg1.register(spec).is_ok() {
                    chosen_vk = Some(vk);
                    assert_eq!(reg1.len(), 1);
                    assert!(reg1.is_registered(high_id));

                    // Verify Win32 allocated slot resolves back to high_id via decode_wm_hotkey
                    let entry = reg1.by_ext_id.get(&high_id).copied().unwrap();
                    assert!((1..=MAX_WIN32_HOTKEY_ID).contains(&entry.win32_id));
                    let fake_lparam =
                        (((vk as usize) << 16) | ((mods.bits() as usize) & 0x0FFF)) as isize;
                    let mapped =
                        decode_wm_hotkey(0, entry.win32_id as usize, fake_lparam).unwrap();
                    assert_eq!(mapped.id, high_id);
                    assert_eq!(mapped.vk_code, vk);

                    // Second registry attempting same OS hotkey must fail with conflict
                    let mut reg2 = GlobalHotkeyRegistry::new(None);
                    let dup = reg2.register(GlobalHotkeySpec {
                        id: 99,
                        modifiers: mods,
                        vk_code: vk,
                    });
                    assert!(matches!(dup, Err(HotkeyError::OsRegisterFailed { .. })));
                    break;
                }
            }
            // reg1 drops here -> must automatically UnregisterHotKey!
        }

        // After reg1 dropped, re-acquiring the exact same hotkey must succeed immediately!
        if let Some(vk) = chosen_vk {
            let mut reg_after_drop = GlobalHotkeyRegistry::new(None);
            let res = reg_after_drop.register(GlobalHotkeySpec {
                id: 42,
                modifiers: mods,
                vk_code: vk,
            });
            assert!(res.is_ok(), "Drop must release OS hotkey slot: {res:?}");
        }
    }
}
