use std::{
    borrow::Cow,
    sync::{Mutex, OnceLock},
    thread,
    time::Duration,
};

use anyhow::{Context, Result};
use arboard::{Clipboard, ImageData};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};

enum SavedClipboard {
    Text(String),
    Image {
        width: usize,
        height: usize,
        bytes: Vec<u8>,
    },
    Empty,
}

/// Two dictations pasted back to back (or a command-mode replace right after a dictation) can
/// each call paste() within the same restore window. Each call used to independently save/
/// restore the clipboard, so a later call could capture an *earlier call's dictated text* as
/// "the clipboard to restore" instead of the user's real previous clipboard - and whichever
/// restore timer fired last won, leaving stray dictated text behind instead of what was there
/// before any of them ran. Track the one true original centrally: only the first paste() in a
/// burst records it, and only the most recent paste()'s restore timer is allowed to act on it.
struct PendingRestore {
    generation: u64,
    original: Option<SavedClipboard>,
}

fn pending_restore() -> &'static Mutex<PendingRestore> {
    static PENDING: OnceLock<Mutex<PendingRestore>> = OnceLock::new();
    PENDING.get_or_init(|| {
        Mutex::new(PendingRestore {
            generation: 0,
            original: None,
        })
    })
}

pub fn inject(text: &str, mode: &str) -> Result<()> {
    match mode {
        "keystroke" => type_text(text),
        _ => paste(text).or_else(|_| type_text(text)),
    }
}

pub fn replace_previous(text: &str, previous: &str, mode: &str) -> Result<()> {
    select_left(previous.encode_utf16().count())?;
    inject(text, mode)
}

fn select_left(length: usize) -> Result<()> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VK_LEFT, VK_SHIFT,
    };

    let key = |code, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let release_shift = key(VK_SHIFT, KEYEVENTF_KEYUP);
    let release_left = key(VK_LEFT, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
    let mut inputs = Vec::new();
    inputs.push(key(VK_SHIFT, KEYBD_EVENT_FLAGS(0)));
    for _ in 0..length {
        inputs.push(key(VK_LEFT, KEYEVENTF_EXTENDEDKEY));
        inputs.push(release_left);
    }
    inputs.push(release_shift);

    let size = std::mem::size_of::<INPUT>() as i32;
    let sent = unsafe { SendInput(&inputs, size) } as usize;
    if sent != inputs.len() {
        if sent != 0 {
            let _ = unsafe { SendInput(&[release_left, release_shift], size) };
        }
        anyhow::bail!("could not select the draft");
    }
    Ok(())
}

/// Applies only the visible difference between what's currently typed at the cursor and a
/// new target text, via Backspace-then-type - never the clipboard, never a synthetic
/// Shift+selection. Used to keep realtime live captions appearing directly in the target
/// document as they're recognized (instead of only in the HUD) without repeating the
/// clipboard-paste-over-a-selection dance many times a second - that mechanism is what made
/// "Fast insert, then refine" occasionally duplicate text, and doing it on every delta would
/// hit the same risk far more often. Since deltas are almost always pure appends, the common
/// case costs nothing to delete and just types the new suffix.
pub fn live_update(previous: &str, next: &str) -> Result<()> {
    if previous == next {
        return Ok(());
    }
    let prefix_len = common_prefix_len(previous, next);
    let to_delete = previous[prefix_len..].encode_utf16().count();
    let mut enigo =
        Enigo::new(&Settings::default()).context("could not initialize system input")?;
    // Defensively release modifiers an earlier paste()/replace_previous() call may have left
    // physically held if its own release keystroke silently failed - Backspace while Control is
    // still down reads to most editors as "delete the previous word", not one character, which
    // would explain far more disappearing than a single Backspace should ever cause.
    let _ = enigo.key(Key::Control, Direction::Release);
    let _ = enigo.key(Key::Shift, Direction::Release);
    let _ = enigo.key(Key::Alt, Direction::Release);
    for _ in 0..to_delete {
        let _ = enigo.key(Key::Backspace, Direction::Click);
    }
    let suffix = &next[prefix_len..];
    if !suffix.is_empty() {
        enigo.text(suffix).context("synthetic typing failed")?;
    }
    Ok(())
}

/// Types text at the cursor with no clipboard and no Backspace at all - used for live realtime
/// captions while speech is still arriving. live_update (Backspace-then-type) turned out to be
/// too fragile to call on every delta: outrunning how fast the target app actually processed
/// each burst desynced Dictum's idea of what was on screen from reality, and the next diff
/// would delete/retype at the wrong position - observed as large stray gaps splitting words
/// apart. A pure append can never do that: there's nothing to miscount, so partial deltas
/// arriving faster than the app can keep up with just queue up correctly instead of corrupting
/// anything. The one-time Backspace-based cleanup in live_update is reserved for the end of the
/// dictation (formatting's polish, or cancellation), when there's no further competing traffic.
pub fn type_only(text: &str) -> Result<()> {
    type_text(text)
}

pub(crate) fn modifiers_held() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0)
}

pub(crate) async fn wait_for_modifiers_to_release() -> bool {
    tokio::time::timeout(Duration::from_millis(1250), async {
        while modifiers_held() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .is_ok()
}

/// Use the editor's text range only when it still contains exactly the draft Dictum wrote.
/// An editor without text ranges leaves the correction available for manual copying.
pub(crate) fn replace_verified_draft(
    previous: &str,
    text: &str,
    may_write: impl Fn() -> bool,
) -> Result<bool> {
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation8, IUIAutomation2, IUIAutomationTextPattern, IUIAutomationTextPattern2,
        IUIAutomationTextRange, TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start,
        TextUnit_Character, UIA_TextPattern2Id, UIA_TextPatternId,
    };

    struct ComApartment;
    impl Drop for ComApartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    let reject = |reason: &str| {
        if std::env::var_os("DICTUM_LOCAL_TIMINGS").is_some() {
            eprintln!("draft verification: {reason}");
        }
        Ok(false)
    };
    if previous.is_empty() || text.is_empty() || !may_write() {
        return reject("insertion no longer current");
    }
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
    let _apartment = ComApartment;
    let automation: IUIAutomation2 =
        unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }?;
    unsafe {
        automation.SetConnectionTimeout(300)?;
        automation.SetTransactionTimeout(350)?;
    }
    let editor = unsafe { automation.GetFocusedElement() }?;
    if unsafe { editor.CurrentIsPassword() }?.as_bool() {
        return reject("protected editor");
    }
    let Ok(pattern) =
        (unsafe { editor.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) })
    else {
        return reject("editor does not expose a text range");
    };
    let start = TextPatternRangeEndpoint_Start;
    let end = TextPatternRangeEndpoint_End;
    let mut selection_caret = None;
    if let Ok(selections) = unsafe { pattern.GetSelection() } {
        match unsafe { selections.Length() }? {
            0 => {}
            1 => {
                let selection = unsafe { selections.GetElement(0) }?;
                if unsafe { selection.CompareEndpoints(start, &selection, end) }? != 0 {
                    return reject("user text is selected");
                }
                selection_caret = Some(selection);
            }
            _ => return reject("editor has multiple selections"),
        }
    }
    let mut caret_active = BOOL::default();
    let caret =
        unsafe { editor.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) }
            .and_then(|pattern| unsafe { pattern.GetCaretRange(&mut caret_active) })
            .ok()
            .filter(|_| caret_active.as_bool())
            .or(selection_caret);
    let Some(caret) = caret else {
        return reject("editor does not expose the cursor");
    };
    if unsafe { caret.CompareEndpoints(start, &caret, end) }? != 0 {
        return reject("editor reports an invalid cursor range");
    }
    // Some editors omit the last space from their text ranges even when speech provided it.
    let mut verified = None;
    for expected in [previous, previous.trim_end_matches(' ')] {
        if expected.is_empty() {
            break;
        }
        let draft = unsafe { caret.Clone() }?;
        let count = i32::try_from(expected.chars().count())?;
        let limit = i32::try_from(expected.encode_utf16().count())?.saturating_add(1);
        unsafe { draft.MoveEndpointByUnit(start, TextUnit_Character, -count) }?;
        if unsafe { draft.GetText(limit) }?
            .as_wide()
            .iter()
            .copied()
            .eq(expected.encode_utf16())
        {
            verified = Some((draft, expected, limit));
            break;
        }
        if expected == previous && !previous.ends_with(' ') {
            break;
        }
    }
    let Some((draft, expected, limit)) = verified else {
        return reject("text before the cursor differs from the draft");
    };
    let focused = unsafe { automation.GetFocusedElement() }?;
    if !unsafe { automation.CompareElements(&editor, &focused) }?.as_bool() || !may_write() {
        return reject("focus changed before selecting the draft");
    }

    let read_selection = || -> Result<Option<IUIAutomationTextRange>> {
        let selections = unsafe { pattern.GetSelection() }?;
        if unsafe { selections.Length() }? == 1 {
            return Ok(Some(unsafe { selections.GetElement(0) }?));
        }
        Ok(None)
    };
    let insert_when_selected = || -> Result<bool> {
        // Selection can be reported asynchronously by the editor.
        for attempt in 0..=4 {
            if !may_write() {
                return Ok(false);
            }
            if let Some(selected) = read_selection().ok().flatten() {
                let exact = unsafe { selected.GetText(limit) }
                    .is_ok_and(|value| value.as_wide().iter().copied().eq(expected.encode_utf16()));
                if exact {
                    let focused = unsafe { automation.GetFocusedElement() }?;
                    if unsafe { automation.CompareElements(&editor, &focused) }?.as_bool()
                        && may_write()
                        && !modifiers_held()
                    {
                        type_only(text)?;
                        return Ok(true);
                    }
                    return Ok(false);
                }
            }
            if attempt < 4 {
                thread::sleep(Duration::from_millis(30));
            }
        }
        Ok(false)
    };
    if unsafe { draft.Select() }.is_ok() && insert_when_selected()? {
        return Ok(true);
    }

    // Try a keyboard selection only if the editor is still at the original, collapsed caret.
    let Some(selection) = read_selection()? else {
        return reject("editor did not report a selection");
    };
    if unsafe { selection.CompareEndpoints(start, &selection, end) }? != 0
        || unsafe { selection.CompareEndpoints(end, &caret, end) }? != 0
    {
        return reject("the selected range could not be verified");
    }
    let focused = unsafe { automation.GetFocusedElement() }?;
    if !unsafe { automation.CompareElements(&editor, &focused) }?.as_bool()
        || !may_write()
        || modifiers_held()
    {
        return reject("focus or modifiers changed before selecting with the keyboard");
    }
    select_left(expected.chars().count())?;
    if insert_when_selected()? {
        return Ok(true);
    }
    reject("the keyboard selection could not be verified")
}

fn common_prefix_len(a: &str, b: &str) -> usize {
    let mut len = 0;
    for (ca, cb) in a.chars().zip(b.chars()) {
        if ca != cb {
            break;
        }
        len += ca.len_utf8();
    }
    len
}

pub fn copy(text: &str) -> Result<()> {
    Clipboard::new()?
        .set_text(text)
        .context("could not write to clipboard")
}

// How long to wait before restoring the user's previous clipboard content. Many apps
// (Electron/Chromium-based editors especially - Slack, Notion, Discord, Teams) don't read
// the clipboard synchronously off the native paste event; they re-read it asynchronously,
// sometimes 100ms+ later. Restoring on a short fixed timer raced that read: if it fired
// after we'd already put the old content back, the app pasted the old text instead of (or
// mixed with) the dictated text. Restoring well after the fact, off the critical path,
// gives virtually any app time to finish before we touch the clipboard again.
const RESTORE_DELAY: Duration = Duration::from_millis(2000);

fn paste(text: &str) -> Result<()> {
    let mut clipboard = Clipboard::new().context("could not open clipboard")?;
    let current = if let Ok(value) = clipboard.get_text() {
        SavedClipboard::Text(value)
    } else if let Ok(image) = clipboard.get_image() {
        SavedClipboard::Image {
            width: image.width,
            height: image.height,
            bytes: image.bytes.into_owned(),
        }
    } else {
        SavedClipboard::Empty
    };
    let generation = {
        let mut pending = pending_restore().lock().unwrap();
        if pending.original.is_none() {
            pending.original = Some(current);
        }
        pending.generation += 1;
        pending.generation
    };
    clipboard
        .set_text(text)
        .context("could not prepare clipboard paste")?;
    thread::sleep(Duration::from_millis(20));
    let mut enigo =
        Enigo::new(&Settings::default()).context("could not initialize system input")?;
    let modifier = Key::Control;
    // Once we start sending the paste keystroke we're committed: a failure here (e.g.
    // releasing the modifier key) must NOT make this function return Err. `inject()` treats
    // any Err from paste() as "nothing was inserted" and retypes the whole text as a
    // fallback - but if Ctrl+V had already reached the target app, that fallback duplicated
    // the text instead of recovering from a real failure.
    let _ = enigo.key(modifier, Direction::Press);
    let _ = enigo.key(Key::Unicode('v'), Direction::Click);
    let _ = enigo.key(modifier, Direction::Release);
    thread::spawn(move || {
        thread::sleep(RESTORE_DELAY);
        let mut pending = pending_restore().lock().unwrap();
        if pending.generation != generation {
            // A later paste() has since taken over; its own timer will do the restore.
            return;
        }
        let Some(original) = pending.original.take() else {
            return;
        };
        drop(pending);
        let Ok(mut clipboard) = Clipboard::new() else {
            return;
        };
        let _ = match original {
            SavedClipboard::Text(value) => clipboard.set_text(value),
            SavedClipboard::Image {
                width,
                height,
                bytes,
            } => clipboard.set_image(ImageData {
                width,
                height,
                bytes: Cow::Owned(bytes),
            }),
            SavedClipboard::Empty => Ok(()),
        };
    });
    Ok(())
}

fn type_text(text: &str) -> Result<()> {
    let mut enigo =
        Enigo::new(&Settings::default()).context("could not initialize system input")?;
    enigo.text(text).context("synthetic typing failed")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_prefix_stops_at_first_difference() {
        assert_eq!(
            common_prefix_len("hello wor", "hello world"),
            "hello wor".len()
        );
        assert_eq!(
            common_prefix_len("hello world", "hello word"),
            "hello wor".len()
        );
        assert_eq!(common_prefix_len("", "hello"), 0);
        assert_eq!(common_prefix_len("hello", "hello"), "hello".len());
    }

    #[test]
    fn common_prefix_does_not_split_multibyte_characters() {
        // "café" / "café2" share "café" (4 chars, 5 bytes since é is 2 bytes in UTF-8).
        assert_eq!(common_prefix_len("café", "café2"), "café".len());
        assert_eq!(common_prefix_len("bonjour", "bonjour"), "bonjour".len());
    }
}
