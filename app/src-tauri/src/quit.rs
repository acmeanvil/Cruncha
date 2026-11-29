// SPDX-License-Identifier: GPL-3.0-or-later
//! Quitting when the page can't answer, and when Windows ends the session (ADR-0032 package 15).
//!
//! Quit goes through the page (ADR-0032 UI-5): it saves the shown document's edits, or the user
//! chooses to lose them, and then closes the window. A page that is hung or hasn't loaded never
//! does, and ⌘Q did nothing. So the page acknowledges each quit request at once (`quit_ack`,
//! before any saving or asking), and a request with no acknowledgement within [`ACK_WAIT`] ends
//! the app after a logged warning. Only a missing acknowledgement does: a page that answered may
//! keep its "unsaved" dialog open as long as the user likes.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tauri::AppHandle;

/// How long the page has to acknowledge a quit request.
pub const ACK_WAIT: Duration = Duration::from_secs(5);

/// Quit requests sent to the page, and the last one it acknowledged.
#[derive(Debug, Default)]
pub struct QuitWatch {
    asked: AtomicU64,
    answered: AtomicU64,
}

impl QuitWatch {
    pub const fn new() -> Self {
        Self { asked: AtomicU64::new(0), answered: AtomicU64::new(0) }
    }

    /// A request is being sent: its number.
    pub fn ask(&self) -> u64 {
        self.asked.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The page received the requests sent so far.
    pub fn answer(&self) {
        self.answered.fetch_max(self.asked.load(Ordering::SeqCst), Ordering::SeqCst);
    }

    /// Has request `n` (or a later one) been acknowledged?
    pub fn answered(&self, n: u64) -> bool {
        self.answered.load(Ordering::SeqCst) >= n
    }
}

/// The app's quit requests.
pub static WATCH: QuitWatch = QuitWatch::new();

/// A quit request was just sent to the page: if it isn't acknowledged within [`ACK_WAIT`], end
/// the app (`RunEvent::Exit` still releases every document; edits the page never sent are
/// lost, which is the most a page that can't answer allows).
pub fn expect_ack(app: &AppHandle) {
    let n = WATCH.ask();
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(ACK_WAIT);
        if !WATCH.answered(n) {
            crate::applog::warn(
                "app",
                format!("quit: the page didn't acknowledge the request within {} s (hung or not loaded): quitting without it", ACK_WAIT.as_secs()),
            );
            app.exit(0);
        }
    });
}

/// Windows ending the session (log off, shut down, restart, an installer's Restart Manager):
/// `WM_QUERYENDSESSION` goes to every top-level window, and tao answers it by default (yes),
/// then exits the process on `WM_ENDSESSION` without `CloseRequested` or `RunEvent::Exit`, so
/// an edit the page hadn't sent was lost. The main window is subclassed: on
/// `WM_QUERYENDSESSION` it registers a shutdown block reason ("Saving your edits"), asks the
/// page to quit as File → Exit does, and answers no, so Windows waits (showing the reason on its
/// "apps are preventing shutdown" screen) while the page saves and closes the window; the app
/// then exits and Windows goes on. "Shut down anyway" sends `WM_ENDSESSION`, which tao turns
/// into an exit as before. The acknowledgement fallback above still applies.
///
/// Not built or run on this machine (macOS); written against windows-sys 0.61's signatures.
#[cfg(windows)]
pub mod windows {
    use std::sync::OnceLock;
    use tauri::{AppHandle, Manager};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};

    static APP: OnceLock<AppHandle> = OnceLock::new();
    const SUBCLASS_ID: usize = 0x4352_554e; // "CRUN"

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        match msg {
            WM_QUERYENDSESSION => {
                if let Some(app) = APP.get() {
                    let reason: Vec<u16> = "Saving your edits before Cruncha closes\0".encode_utf16().collect();
                    // SAFETY: `hwnd` is this window; the string is NUL-terminated and outlives the call.
                    unsafe { ShutdownBlockReasonCreate(hwnd, reason.as_ptr()) };
                    crate::applog::info("app", "the session is ending: asking the page to quit");
                    // Not from inside this window procedure: the page is reached once it returns.
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || crate::on_menu(&a, "quit"));
                    return 0; // not yet: the page closes the window when it's done
                }
                // SAFETY: the subclass procedure's contract.
                unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
            }
            WM_ENDSESSION => {
                // Ending anyway, or cancelled: the reason has done its job either way.
                // SAFETY: `hwnd` is this window.
                unsafe { ShutdownBlockReasonDestroy(hwnd) };
                unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
            }
            _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
        }
    }

    /// Subclass the main window (on the main thread, from setup).
    pub fn install(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let Some(w) = app.get_webview_window("main") else {
            crate::applog::error("app", "end-session handler: no main window");
            return;
        };
        match w.hwnd() {
            Ok(h) => {
                // SAFETY: called on the thread that owns the window; `proc` has SUBCLASSPROC's signature.
                let ok = unsafe { SetWindowSubclass(h.0 as HWND, Some(proc), SUBCLASS_ID, 0) };
                if ok == 0 {
                    crate::applog::error("app", "end-session handler: SetWindowSubclass failed");
                } else {
                    crate::applog::info("app", "end-session handler installed");
                }
            }
            Err(e) => crate::applog::error("app", format!("end-session handler: no window handle: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::QuitWatch;

    #[test]
    fn a_request_counts_as_answered_only_once_the_page_acknowledged_it() {
        let w = QuitWatch::new();
        let first = w.ask();
        assert!(!w.answered(first), "nothing acknowledged yet");
        w.answer();
        assert!(w.answered(first));
        // A second request (⌘Q again) needs its own acknowledgement.
        let second = w.ask();
        assert!(!w.answered(second));
        w.answer();
        assert!(w.answered(second) && w.answered(first));
    }

    #[test]
    fn an_acknowledgement_before_any_request_does_not_cover_a_later_one() {
        let w = QuitWatch::new();
        w.answer();
        let n = w.ask();
        assert!(!w.answered(n));
    }
}
