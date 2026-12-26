//! The global keyboard and mouse hooks, on a thread of their own.
//!
//! The keyboard hook is always installed, the mouse hook only while the wheel is open.
//! Nothing slow may run here: Windows waits for the hooks before it delivers input.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::sync_channel;
use std::thread;

use parking_lot::Mutex;
use soundwheel_core::model::{ALT, CTRL, HotkeyBinding, SHIFT, WIN};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use super::keys::KeyEngine;
use super::mouse::{Button, MouseEngine, MouseInput};
use super::{HotkeyId, InputEvent, send};

/// Thread messages.
const SEND_MASK: u32 = WM_APP + 1;
const UPDATE_MOUSE_HOOK: u32 = WM_APP + 2;

/// Hook procedures get no user data, so their state is global.
static SHARED: OnceLock<Shared> = OnceLock::new();

struct Shared {
    keys: Mutex<KeyEngine>,
    mouse: Mutex<MouseEngine>,
    sink: Box<dyn Fn(InputEvent) + Send + Sync>,
    thread: AtomicU32,
}

impl Shared {
    fn post(&self, message: u32) {
        let thread = self.thread.load(Ordering::Acquire);
        if let Err(e) = unsafe { PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0)) } {
            log::warn!("Hook thread could not be reached: {e}");
        }
    }
}

/// Handle to the hooks. They stay installed until the process ends.
#[derive(Clone, Copy)]
pub struct Hooks(&'static Shared);

impl Hooks {
    /// Installs the keyboard hook. `sink` runs on the hook thread and must return at once.
    /// Can only be called once.
    pub fn start(sink: impl Fn(InputEvent) + Send + Sync + 'static) -> Result<Self> {
        let shared = SHARED.get_or_init(|| Shared {
            keys: Mutex::new(KeyEngine::new()),
            mouse: Mutex::new(MouseEngine::new()),
            sink: Box::new(sink),
            thread: AtomicU32::new(0),
        });
        let (ready, started) = sync_channel(1);
        thread::Builder::new()
            .name("input hooks".into())
            .spawn(move || run(shared, |result| drop(ready.send(result))))
            .map_err(|e| {
                windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string())
            })?;
        started
            .recv()
            .unwrap_or_else(|_| Err(windows::Win32::Foundation::E_FAIL.into()))?;
        Ok(Self(shared))
    }

    pub fn set_bindings(&self, bindings: Vec<(HotkeyId, HotkeyBinding)>) {
        self.0.keys.lock().set_bindings(bindings);
    }

    /// The next combination (or single key) is reported as [`InputEvent::Captured`].
    pub fn begin_capture(&self, single_key: bool) {
        self.0.keys.lock().begin_capture(single_key);
    }

    pub fn cancel_capture(&self) {
        self.0.keys.lock().cancel_capture();
    }

    /// Starts watching the mouse for the wheel. `block` keeps all input from other programs.
    pub fn open_wheel(&self, block: bool, cursor: (i32, i32)) {
        self.0.keys.lock().block_others = block;
        self.0.mouse.lock().start(block, cursor);
        self.0.post(UPDATE_MOUSE_HOOK);
    }

    pub fn close_wheel(&self) {
        self.0.keys.lock().block_others = false;
        self.0.mouse.lock().stop();
        self.0.post(UPDATE_MOUSE_HOOK);
    }
}

fn run(shared: &'static Shared, ready: impl FnOnce(Result<()>)) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE); // creates the message queue
        shared.thread.store(GetCurrentThreadId(), Ordering::Release);
        let hook = GetModuleHandleW(None).and_then(|module| {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), Some(module.into()), 0)
        });
        let installed = hook.is_ok();
        ready(hook.map(|_| ()));
        if !installed {
            return;
        }
        let mouse_hook = Cell::new(None);
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            match msg.message {
                SEND_MASK => send::mask_key(),
                UPDATE_MOUSE_HOOK => update_mouse_hook(shared, &mouse_hook),
                _ => {
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

fn update_mouse_hook(shared: &Shared, hook: &Cell<Option<HHOOK>>) {
    let done = shared.mouse.lock().is_done();
    match (hook.get(), done) {
        (None, false) => {
            let installed = unsafe {
                GetModuleHandleW(None)
                    .and_then(|m| SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), Some(m.into()), 0))
            };
            match installed {
                Ok(h) => hook.set(Some(h)),
                Err(e) => log::warn!("Mouse hook could not be installed: {e}"),
            }
        }
        (Some(h), true) => {
            hook.set(None);
            if let Err(e) = unsafe { UnhookWindowsHookEx(h) } {
                log::warn!("Mouse hook could not be removed: {e}");
            }
        }
        _ => {}
    }
}

/// Modifier bits held right now.
fn current_modifiers() -> u32 {
    let down = |vk: i32| unsafe { GetAsyncKeyState(vk) } < 0;
    [
        (ALT, down(0x12)),
        (CTRL, down(0x11)),
        (SHIFT, down(0x10)),
        (WIN, down(0x5B) || down(0x5C)),
    ]
    .into_iter()
    .filter_map(|(bit, held)| held.then_some(bit))
    .sum()
}

unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0
        && let Some(shared) = SHARED.get()
    {
        let data = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let down = match wparam.0 as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(true),
            WM_KEYUP | WM_SYSKEYUP => Some(false),
            _ => None,
        };
        // Keys sent by programs (also our own push-to-talk key) are never hotkeys.
        let injected = data.flags.contains(LLKHF_INJECTED);
        if let (Some(down), false) = (down, injected) {
            let verdict =
                shared
                    .keys
                    .lock()
                    .handle(data.vkCode, down, data.time, current_modifiers());
            verdict.events.into_iter().for_each(&shared.sink);
            if verdict.mask {
                shared.post(SEND_MASK);
            }
            if verdict.swallow {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn mouse_input(message: u32, data: &MSLLHOOKSTRUCT) -> Option<MouseInput> {
    let high = (data.mouseData >> 16) as u16;
    let x_button = if high == 1 { Button::X1 } else { Button::X2 };
    Some(match message {
        WM_MOUSEMOVE => MouseInput::Move {
            x: data.pt.x,
            y: data.pt.y,
        },
        WM_MOUSEWHEEL => MouseInput::Wheel(i32::from(high as i16)),
        WM_MOUSEHWHEEL => MouseInput::HorizontalWheel,
        WM_LBUTTONDOWN => MouseInput::Down(Button::Left),
        WM_RBUTTONDOWN => MouseInput::Down(Button::Right),
        WM_MBUTTONDOWN => MouseInput::Down(Button::Middle),
        WM_XBUTTONDOWN => MouseInput::Down(x_button),
        WM_LBUTTONUP => MouseInput::Up(Button::Left),
        WM_RBUTTONUP => MouseInput::Up(Button::Right),
        WM_MBUTTONUP => MouseInput::Up(Button::Middle),
        WM_XBUTTONUP => MouseInput::Up(x_button),
        _ => return None,
    })
}

unsafe extern "system" fn mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0
        && let Some(shared) = SHARED.get()
    {
        let data = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let injected = data.flags & LLMHF_INJECTED != 0;
        if let (Some(input), false) = (mouse_input(wparam.0 as u32, data), injected) {
            let (swallow, event, done) = {
                let mut engine = shared.mouse.lock();
                let (swallow, event) = engine.handle(input);
                (swallow, event, engine.is_done())
            };
            event.into_iter().for_each(&shared.sink);
            if done {
                shared.post(UPDATE_MOUSE_HOOK);
            }
            if swallow {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
