//! System clipboard commands for PuTTY-style terminal copy/paste (copy on select,
//! right-click / middle-click / Shift+Insert paste). Routed through `arboard` so
//! clipboard access works reliably outside webview user gestures without prompting.

use std::sync::{Mutex, OnceLock};

use crate::error::CommandError;

static CLIPBOARD: OnceLock<Mutex<Option<arboard::Clipboard>>> = OnceLock::new();

fn with_clipboard<T>(
    op: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, CommandError> {
    let lock = CLIPBOARD.get_or_init(|| Mutex::new(arboard::Clipboard::new().ok()));
    let mut guard = lock.lock().map_err(|_| CommandError {
        message: "clipboard lock poisoned".to_string(),
    })?;
    if guard.is_none() {
        *guard = Some(arboard::Clipboard::new().map_err(|e| CommandError {
            message: e.to_string(),
        })?);
    }
    let cb = guard.as_mut().expect("clipboard initialized");
    op(cb).map_err(|e| CommandError {
        message: e.to_string(),
    })
}

/// Read the system clipboard as text.
#[tauri::command]
#[specta::specta]
pub fn clipboard_read_text() -> Result<String, CommandError> {
    with_clipboard(|cb| cb.get_text())
}

/// Put `text` on the system clipboard.
#[tauri::command]
#[specta::specta]
pub fn clipboard_write_text(text: String) -> Result<(), CommandError> {
    with_clipboard(|cb| cb.set_text(text))
}
