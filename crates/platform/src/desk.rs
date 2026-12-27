//! The icons on the desktop: hiding them, bringing them back, and the mouse on the empty desktop.
//!
//! Only the list with the icons is hidden, not the desktop behind it, which goes on answering the right button. The setting
//! of Windows ("Show desktop icons") is left alone. As long as the note exists the icons are ours to show again:
//! on exit, by the guard process, or on the next start.
use crate::util::{data_dir, hwnd, id, reg_u32};
use crate::wins::{class, is_shell, pid};
use crate::Post;
use smooth_core::lasso::Lasso;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn note() -> PathBuf {
    data_dir().join("icons.txt")
}

/// Is this window of Explorer the desktop, rather than a folder?
fn is_desktop(root: HWND) -> bool {
    matches!(class(root).as_str(), "Progman" | "WorkerW") && is_shell(pid(root))
}
/// The list with the icons. It lives in `Progman`, or in a `WorkerW` once something has moved behind it.
fn list() -> Option<HWND> {
    unsafe {
        for top in [w!("Progman"), w!("WorkerW")] {
            let mut after = None;
            while let Ok(h) = FindWindowExW(None, after, top, None) {
                if is_desktop(h) {
                    let found = FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).and_then(|v| FindWindowExW(Some(v), None, w!("SysListView32"), None));
                    if found.is_ok() {
                        return found.ok();
                    }
                }
                after = Some(h);
            }
        }
    }
    None
}
/// Is it the one with the icons of the desktop? Other programs have such lists too.
pub fn is_list(h: isize) -> bool {
    is_desktop(unsafe { GetAncestor(hwnd(h), GA_ROOT) })
}

/// Hide the icons, also when Explorer has shown them again.
pub fn hide() {
    let Some(h) = list().filter(|h| unsafe { IsWindowVisible(*h) }.as_bool()) else { return };
    if smooth_core::store::write_atomic(&note(), b"hidden").is_ok() {
        // Not waiting: if Explorer hangs, the bar must not hang with it.
        let _ = unsafe { ShowWindowAsync(h, SW_HIDE) };
    }
}
/// Show them again, unless it was not us who hid them. Safe to call at any time, from any process.
pub fn restore() {
    if !note().exists() {
        return;
    }
    // Without a list Explorer is not running, and a new one shows its icons by itself.
    if let Some(h) = list().filter(|_| reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "HideIcons") != Some(1)) {
        let _ = unsafe { ShowWindowAsync(h, SW_SHOWNA) };
    }
    let _ = std::fs::remove_file(note());
}

/// The desktop as a window of its own, to lie just above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub desktop: isize,
    /// Left, top, width and height, in desktop pixels.
    pub area: (i32, i32, i32, i32),
}
static DRAWN: Mutex<Option<Drawn>> = Mutex::new(None);
/// Whether the interface has been told and has not looked yet. A mouse may move a thousand times a second.
static TOLD: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);

/// The box to show now, if any.
pub fn drawn() -> Option<Drawn> {
    TOLD.store(false, SeqCst);
    *DRAWN.lock().unwrap()
}

struct Hand {
    lasso: Lasso,
    desktop: isize,
    post: Post<()>,
}
thread_local! {
    static HAND: RefCell<Option<Hand>> = const { RefCell::new(None) };
}
impl Hand {
    fn show(&self, d: Option<Drawn>) {
        *DRAWN.lock().unwrap() = d;
        if !TOLD.swap(true, SeqCst) {
            (self.post)(());
        }
    }
    fn let_go(&mut self) {
        if self.lasso.release() {
            self.show(None);
        }
    }
    fn input(&mut self, buttons: u32) {
        // This is about the buttons of the mouse itself, which may be the other way round for left-handers.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let (down, up, key) = if swapped { (RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_UP, VK_RBUTTON) } else { (RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP, VK_LBUTTON) };
        if buttons & down != 0 {
            self.let_go();
            let (x, y) = crate::util::cursor();
            let root = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
            if is_desktop(root) {
                self.desktop = id(root);
                self.lasso.press((x, y));
            }
        } else if buttons & up != 0 {
            self.let_go();
        } else if self.lasso.held() {
            // The release may have gone to the lock screen or to an administrator prompt.
            if unsafe { GetAsyncKeyState(key.0 as i32) } >= 0 {
                self.let_go();
            } else if let Some(area) = self.lasso.drag(crate::util::cursor()) {
                self.show(Some(Drawn { desktop: self.desktop, area }));
            }
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_INPUT {
            let (mut r, mut n) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
            let got = GetRawInputData(HRAWINPUT(l.0 as _), RID_INPUT, Some(&mut r as *mut _ as _), &mut n, size_of::<RAWINPUTHEADER>() as u32);
            if got != u32::MAX && r.header.dwType == RIM_TYPEMOUSE.0 {
                let buttons = r.data.mouse.Anonymous.Anonymous.usButtonFlags as u32;
                HAND.with_borrow_mut(|x| {
                    if let Some(x) = x {
                        x.input(buttons);
                    }
                });
            }
        }
        DefWindowProcW(h, m, w, l)
    }
}

/// Listen to the mouse, on a thread of its own. It is told about every movement but never holds one up, which a hook would.
/// Does nothing if it is listening already.
pub fn listen(post: Post<()>) {
    if THREAD.load(SeqCst) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("desktop", move || unsafe {
        let mouse = |flags, h| RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: flags, hwndTarget: h };
        let size = size_of::<RAWINPUTDEVICE>() as u32;
        let open = || -> Result<HWND> {
            let hi = GetModuleHandleW(None)?;
            // From the second time on the class is there already.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("SmoothDesktop"), ..Default::default() });
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("SmoothDesktop"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi.into()), None)?;
            RegisterRawInputDevices(&[mouse(RIDEV_INPUTSINK, h)], size)?;
            Ok(h)
        };
        let h = open();
        if h.is_ok() {
            HAND.set(Some(Hand { lasso: Lasso::default(), desktop: 0, post }));
            THREAD.store(GetCurrentThreadId(), SeqCst);
        }
        let _ = tx.send(());
        let Ok(h) = h else { return };
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        let _ = RegisterRawInputDevices(&[mouse(RIDEV_REMOVE, HWND::default())], size);
        if let Some(mut x) = HAND.take() {
            x.let_go();
        }
        let _ = DestroyWindow(h);
        THREAD.store(0, SeqCst);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}
pub fn stop() {
    let t = THREAD.load(SeqCst);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        for _ in 0..50 {
            if THREAD.load(SeqCst) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}
