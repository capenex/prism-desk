//! 平台无关的剪贴板 / 系统动作抽象（铁律 1：零 OS 句柄，纯数据 + 极薄 trait）
//!
//! L3 组件只产出 `SystemAction` 纯数据请求，或通过 `ClipboardProvider` 读写文本；
//! 真正的 Win32 剪贴板落地由宿主层（apps / platform 适配器）实现该 trait。

/// 组件向宿主发出的系统级动作请求（纯数据，可排队、可测试、可回放）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemAction {
    /// 将文本写入系统剪贴板。
    SetClipboardText(String),
    /// 请求读取剪贴板文本（宿主读取后以粘贴事件回灌）。
    RequestClipboardText,
    /// 以系统默认程序打开 URL / 路径。
    OpenExternal(String),
}

/// 剪贴板读写能力抽象。
pub trait ClipboardProvider {
    fn get_text(&mut self) -> Option<String>;
    fn set_text(&mut self, text: &str) -> bool;
}

/// 进程内内存剪贴板：单测与无头渲染场景的默认实现。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryClipboard {
    pub content: Option<String>,
}

impl ClipboardProvider for MemoryClipboard {
    fn get_text(&mut self) -> Option<String> {
        self.content.clone()
    }

    fn set_text(&mut self, text: &str) -> bool {
        self.content = Some(text.to_string());
        true
    }
}

/// 将一组动作中的剪贴板写入落地到 provider，返回未被处理的其余动作。
pub fn drain_clipboard_actions(
    actions: Vec<SystemAction>,
    provider: &mut dyn ClipboardProvider,
) -> Vec<SystemAction> {
    let mut rest = Vec::new();
    for a in actions {
        match a {
            SystemAction::SetClipboardText(t) => {
                provider.set_text(&t);
            }
            other => rest.push(other),
        }
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_clipboard_roundtrip() {
        let mut c = MemoryClipboard::default();
        assert_eq!(c.get_text(), None);
        assert!(c.set_text("你好"));
        assert_eq!(c.get_text().as_deref(), Some("你好"));
    }

    #[test]
    fn drain_applies_set_and_keeps_others() {
        let mut c = MemoryClipboard::default();
        let rest = drain_clipboard_actions(
            vec![
                SystemAction::SetClipboardText("x".into()),
                SystemAction::RequestClipboardText,
            ],
            &mut c,
        );
        assert_eq!(c.content.as_deref(), Some("x"));
        assert_eq!(rest, vec![SystemAction::RequestClipboardText]);
    }
}
