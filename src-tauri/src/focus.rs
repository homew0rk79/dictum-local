use serde::Serialize;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::GUITHREADINFO;

#[derive(Debug, Clone, Serialize)]
pub struct FocusedApp {
    pub name: String,
    pub context: String,
    #[serde(skip)]
    keyboard_target: Option<KeyboardTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KeyboardTarget {
    window: isize,
    control: isize,
}

impl FocusedApp {
    pub(crate) fn still_focused(&self) -> bool {
        self.keyboard_target.is_some() && self.keyboard_target == keyboard_target()
    }

    pub(crate) fn caret_bounds(&self) -> Option<RECT> {
        use windows::Win32::Graphics::Gdi::ClientToScreen;

        let (window, info) = foreground_info()?;
        let target = self.keyboard_target?;
        if target.window != window.0 as isize
            || target.control != info.hwndFocus.0 as isize
            || info.hwndCaret.0.is_null()
        {
            return None;
        }
        let mut origin = POINT {
            x: info.rcCaret.left,
            y: info.rcCaret.top,
        };
        let mut end = POINT {
            x: info.rcCaret.right,
            y: info.rcCaret.bottom,
        };
        if !unsafe { ClientToScreen(info.hwndCaret, &mut origin) }.as_bool()
            || !unsafe { ClientToScreen(info.hwndCaret, &mut end) }.as_bool()
        {
            return None;
        }
        Some(RECT {
            left: origin.x,
            top: origin.y,
            right: end.x,
            bottom: end.y,
        })
    }

    pub(crate) fn focused_edit_bounds(&self) -> Option<RECT> {
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_MULTITHREADED,
        };
        use windows::Win32::UI::Accessibility::{
            CUIAutomation8, IUIAutomation2, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
        };

        if !self.still_focused() {
            return None;
        }
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .ok()?;
        let bounds = (|| {
            let automation: IUIAutomation2 =
                unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok()?;
            unsafe { automation.SetConnectionTimeout(120) }.ok()?;
            unsafe { automation.SetTransactionTimeout(120) }.ok()?;
            let editor = unsafe { automation.GetFocusedElement() }.ok()?;
            let kind = unsafe { editor.CurrentControlType() }.ok()?;
            if kind != UIA_EditControlTypeId && kind != UIA_DocumentControlTypeId {
                return None;
            }
            let bounds = unsafe { editor.CurrentBoundingRectangle() }.ok()?;
            (bounds.right > bounds.left && bounds.bottom > bounds.top && self.still_focused())
                .then_some(bounds)
        })();
        unsafe { CoUninitialize() };
        bounds
    }

    pub(crate) fn fallback_anchor(&self) -> Option<RECT> {
        use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};

        let mut cursor = POINT::default();
        let cursor = unsafe { GetCursorPos(&mut cursor) }.ok().map(|_| cursor);
        let window = self.keyboard_target.and_then(|target| {
            let mut rect = RECT::default();
            unsafe { GetWindowRect(HWND(target.window as _), &mut rect) }.ok()?;
            Some(rect)
        });
        let anchor = match (cursor, window) {
            (Some(point), Some(rect))
                if (rect.left..rect.right).contains(&point.x)
                    && (rect.top..rect.bottom).contains(&point.y) =>
            {
                point
            }
            (_, Some(rect)) => POINT {
                x: rect.left + (rect.right - rect.left) / 2,
                y: rect.bottom,
            },
            (Some(point), None) => point,
            (None, None) => return None,
        };
        Some(RECT {
            left: anchor.x,
            top: anchor.y,
            right: anchor.x,
            bottom: anchor.y,
        })
    }
}

pub fn current() -> FocusedApp {
    let keyboard_target = keyboard_target();
    let name = platform_title().unwrap_or_else(|| "Unknown application".into());
    let lower = name.to_lowercase();
    let context = if ["code", "terminal", "studio", "intellij", "zed", "sublime"]
        .iter()
        .any(|v| lower.contains(v))
    {
        "code"
    } else if ["slack", "discord", "teams", "whatsapp", "messages"]
        .iter()
        .any(|v| lower.contains(v))
    {
        "chat"
    } else if ["mail", "gmail", "outlook", "notion", "word", "docs"]
        .iter()
        .any(|v| lower.contains(v))
    {
        "formal writing"
    } else {
        "general writing"
    };
    FocusedApp {
        name,
        context: context.into(),
        keyboard_target,
    }
}

fn keyboard_target() -> Option<KeyboardTarget> {
    let (window, info) = foreground_info()?;
    Some(KeyboardTarget {
        window: window.0 as isize,
        control: info.hwndFocus.0 as isize,
    })
}

fn foreground_info() -> Option<(HWND, GUITHREADINFO)> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
    };
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let window = unsafe { GetForegroundWindow() };
    let thread = unsafe { GetWindowThreadProcessId(window, None) };
    if thread == 0 {
        return None;
    }
    unsafe { GetGUIThreadInfo(thread, &mut info) }.ok()?;
    if window != unsafe { GetForegroundWindow() } || info.hwndFocus.0.is_null() {
        return None;
    }
    Some((window, info))
}

fn platform_title() -> Option<String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
    };
    unsafe {
        let window = GetForegroundWindow();
        let length = GetWindowTextLengthW(window);
        if length == 0 {
            return None;
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = GetWindowTextW(window, &mut buffer);
        Some(String::from_utf16_lossy(&buffer[..copied as usize]))
    }
}
