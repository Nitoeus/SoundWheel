//! The wheel and the notification: windows above everything else, on their own thread.

mod canvas;
mod emoji;
mod osd;
mod palette;
mod wheel;
mod wheel_view;
mod window;

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

pub use emoji::EmojiRasterizer;
pub use osd::OsdRequest;
pub use wheel::{WheelRequest, WheelResult};

use crate::raw_input;
use osd::Osd;
use wheel::Wheel;
use window::{OverlayWindow, default_proc, register_class};

/// Cursor polling while no raw input arrived yet.
const POLL: Duration = Duration::from_millis(8);

enum Command {
    Open(Box<WheelRequest>),
    Release,
    Cancel,
    Scroll(i32),
    MoveBlocked(i32, i32),
    Progress(HashMap<String, f32>),
    Osd(OsdRequest),
}

/// Handle to the overlay thread, which lives until the process ends.
#[derive(Clone)]
pub struct Overlay {
    commands: Sender<Command>,
    thread: u32,
}

impl Overlay {
    /// `on_closed` runs on the overlay thread whenever the wheel was closed.
    pub fn start(on_closed: impl Fn(WheelResult) + Send + 'static) -> Result<Self> {
        let (commands, receiver) = channel();
        let (ready, started) = sync_channel(1);
        let run = move || match Thread::new(receiver, Box::new(on_closed)) {
            Ok(mut thread) => {
                let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
                thread.run();
            }
            Err(e) => drop(ready.send(Err(e))),
        };
        thread::Builder::new()
            .name("overlay".into())
            .spawn(run)
            .map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        let thread = started.recv().unwrap_or_else(|_| Err(E_FAIL.into()))?;
        Ok(Self { commands, thread })
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_ok() {
            let _ = unsafe { PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0)) };
        }
    }

    pub fn open_wheel(&self, request: WheelRequest) {
        self.send(Command::Open(Box::new(request)));
    }

    /// Closes the wheel and chooses the selected sound.
    pub fn release_wheel(&self) {
        self.send(Command::Release);
    }

    pub fn cancel_wheel(&self) {
        self.send(Command::Cancel);
    }

    pub fn scroll(&self, notches: i32) {
        self.send(Command::Scroll(notches));
    }

    pub fn move_blocked(&self, dx: i32, dy: i32) {
        self.send(Command::MoveBlocked(dx, dy));
    }

    /// Progress (0..=1) of the playing sounds, by sound id.
    pub fn set_progress(&self, progress: HashMap<String, f32>) {
        self.send(Command::Progress(progress));
    }

    pub fn notify(&self, request: OsdRequest) {
        self.send(Command::Osd(request));
    }
}

thread_local! {
    /// Raw movement collected by the window procedure.
    static MOVEMENT: RefCell<(i32, i32)> = const { RefCell::new((0, 0)) };
}

struct Thread {
    commands: Receiver<Command>,
    on_closed: Box<dyn Fn(WheelResult)>,
    wheel: Wheel,
    osd: Osd,
}

impl Thread {
    fn new(commands: Receiver<Command>, on_closed: Box<dyn Fn(WheelResult)>) -> Result<Self> {
        let instance = register_class(Some(window_proc))?;
        let wheel = Wheel::new(OverlayWindow::new(instance, w!("SoundWheel Wheel"))?)?;
        let osd = Osd::new(OverlayWindow::new(instance, w!("SoundWheel Notification"))?)?;
        log::info!("Overlay ready ({:?})", wheel.handle());
        Ok(Self {
            commands,
            on_closed,
            wheel,
            osd,
        })
    }

    fn run(&mut self) {
        loop {
            pump_messages();
            while let Ok(command) = self.commands.try_recv() {
                self.execute(command);
            }
            let (dx, dy) = MOVEMENT.take();
            if (dx, dy) != (0, 0) {
                self.wheel.move_raw(dx, dy);
            }
            let next = self.draw();
            if next == Some(Duration::ZERO) {
                let _ = unsafe { DwmFlush() }; // wait for the next screen refresh
                continue;
            }
            let timeout = next.map_or(u32::MAX, |d| d.as_millis().max(1) as u32);
            unsafe { MsgWaitForMultipleObjectsEx(None, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        }
    }

    fn execute(&mut self, command: Command) {
        let closed = match command {
            Command::Open(request) => {
                self.wheel.open(*request);
                None
            }
            Command::Release => self.wheel.close(true),
            Command::Cancel => self.wheel.close(false),
            Command::Scroll(notches) => {
                self.wheel.scroll(notches);
                None
            }
            Command::MoveBlocked(dx, dy) => {
                self.wheel.move_blocked(dx, dy);
                None
            }
            Command::Progress(progress) => {
                self.wheel.set_progress(progress);
                None
            }
            Command::Osd(request) => {
                if let Err(e) = self.osd.show(&request) {
                    log::warn!("Notification could not be drawn: {e}");
                }
                None
            }
        };
        if let Some(result) = closed {
            (self.on_closed)(result);
        }
    }

    /// Draws both windows; returns when to come back.
    fn draw(&mut self) -> Option<Duration> {
        let wheel = match self.wheel.frame() {
            Ok(true) => Some(Duration::ZERO),
            Ok(false) => self.wheel.is_open().then_some(POLL),
            Err(e) => {
                log::warn!("Wheel could not be drawn: {e}");
                Some(Duration::from_millis(100))
            }
        };
        let osd = self.osd.frame().unwrap_or_else(|e| {
            log::warn!("Notification could not be drawn: {e}");
            None
        });
        [wheel, osd].into_iter().flatten().min()
    }
}

fn pump_messages() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_INPUT
        && let Some((dx, dy)) = raw_input::movement(lparam)
    {
        MOVEMENT.with_borrow_mut(|m| *m = (m.0 + dx, m.1 + dy));
    }
    unsafe { default_proc(window, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::Canvas;
    use palette::Palette;
    use soundwheel_core::wheel::{WheelPage, WheelSlice};
    use std::time::Instant;
    use wheel_view::WheelFrame;
    use windows_numerics::Matrix3x2;

    /// The wheel must be cheap enough to follow the pointer at 60 Hz.
    #[test]
    fn drawing_the_full_wheel_is_fast() {
        let slice = |i: usize| {
            Some(WheelSlice {
                sound_id: i.to_string(),
                name: format!("Sound number {i}"),
                icon: Some("🔥".into()),
            })
        };
        let page = WheelPage {
            board_id: "b".into(),
            title: "List".into(),
            icon: None,
            slices: (0..12).map(slice).collect(),
        };
        let mut canvas = Canvas::new().unwrap();
        let mut times = Vec::new();
        for i in 0..20 {
            let mut highlight = vec![0.0; 12];
            highlight[i % 12] = 1.0;
            let frame = WheelFrame {
                page: &page,
                page_index: 1,
                page_count: 3,
                size: 520.0,
                selected: Some(i % 12),
                highlight: &highlight,
                progress: &[Some(0.4)],
                pointer: (100.0, 0.0),
                cancel_text: "Cancel",
                palette: Palette::new(false, [0x22, 0xC5, 0x5E]),
            };
            let start = Instant::now();
            let center = Matrix3x2::translation(284.0, 284.0);
            canvas
                .draw((568, 568), center, |c| wheel_view::draw(c, &frame))
                .unwrap();
            times.push(start.elapsed());
        }
        times.sort();
        assert!(
            times[10] < Duration::from_millis(16),
            "median {:?}",
            times[10]
        );
        let pixels = canvas.to_rgba();
        let alpha = |x: usize, y: usize| pixels[(y * 568 + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert!(alpha(284, 284) > 240);
    }

    /// Writes raw RGBA pictures of the wheel for a look by eye:
    /// `SOUNDWHEEL_PREVIEW_DIR=… cargo test … save_pictures -- --ignored`
    #[test]
    #[ignore = "writes files"]
    fn save_pictures() {
        let folder = std::path::PathBuf::from(std::env::var("SOUNDWHEEL_PREVIEW_DIR").unwrap());
        let icons = [
            "🔥", "😂", "🎺", "🚨", "👏", "🐸", "💀", "🥁", "🎉", "🤡", "🦆", "⚡",
        ];
        let mut canvas = Canvas::new().unwrap();
        for (name, light, count, selected) in [
            ("dark", false, 8, Some(1)),
            ("light", true, 12, Some(4)),
            ("idle", false, 5, None),
        ] {
            let slice = |i: usize| {
                (i != 3).then(|| WheelSlice {
                    sound_id: i.to_string(),
                    name: [
                        "Bruh",
                        "Air Horn Remix",
                        "Sad Trombone",
                        "Çok uzun bir ses adı",
                    ][i % 4]
                        .into(),
                    icon: Some(icons[i].into()),
                })
            };
            let page = WheelPage {
                board_id: "b".into(),
                title: "Sounds".into(),
                icon: Some("🎵".into()),
                slices: (0..count).map(slice).collect(),
            };
            let highlight: Vec<f32> = (0..count)
                .map(|i| if Some(i) == selected { 1.0 } else { 0.0 })
                .collect();
            let frame = WheelFrame {
                page: &page,
                page_index: 1,
                page_count: 3,
                size: 520.0,
                selected,
                highlight: &highlight,
                progress: &[Some(0.4)],
                pointer: if selected.is_some() {
                    (120.0, -60.0)
                } else {
                    (0.0, 0.0)
                },
                cancel_text: "Cancel",
                palette: Palette::new(light, [0x22, 0xC5, 0x5E]),
            };
            let center = Matrix3x2::translation(284.0, 284.0);
            canvas
                .draw((568, 568), center, |c| wheel_view::draw(c, &frame))
                .unwrap();
            std::fs::write(folder.join(format!("{name}.rgba")), canvas.to_rgba()).unwrap();
        }
    }
}
