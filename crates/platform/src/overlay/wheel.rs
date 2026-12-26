//! State and animation of the open wheel.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use soundwheel_core::geometry::{clamp_length, hit_test};
use soundwheel_core::wheel::WheelPage;
use windows::Win32::Foundation::HWND;
use windows::core::Result;
use windows_numerics::Matrix3x2;

use super::canvas::Canvas;
use super::palette::Palette;
use super::wheel_view::{self, WheelFrame};
use super::window::OverlayWindow;
use crate::raw_input;
use crate::screen::{cursor, monitor_at};

const MARGIN: f32 = 24.0;
const DEAD_ZONE: f32 = 28.0;
const OPEN: Duration = Duration::from_millis(105);
const CLOSE: Duration = Duration::from_millis(80);
const PAGE_TURN: Duration = Duration::from_millis(140);
/// Speed of the highlight, per second.
const HIGHLIGHT_SPEED: f32 = 24.0;

/// What to show, collected when the wheel opens.
#[derive(Clone)]
pub struct WheelRequest {
    pub pages: Vec<WheelPage>,
    pub first_page: usize,
    /// Diameter in logical units.
    pub size: f32,
    pub at_center: bool,
    pub light: bool,
    pub accent: [u8; 3],
    pub cancel_text: String,
}

/// How the wheel was closed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WheelResult {
    pub sound_id: Option<String>,
    /// Set when the user scrolled to another list.
    pub board_id: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Hidden,
    Open,
    Closing,
}

pub(super) struct Wheel {
    window: OverlayWindow,
    canvas: Canvas,
    request: Option<WheelRequest>,
    phase: Phase,
    page: usize,
    pointer: (f32, f32),
    selected: Option<usize>,
    highlight: Vec<f32>,
    progress: HashMap<String, f32>,
    /// Raw mouse input arrives; otherwise the cursor position is used.
    raw_seen: bool,
    origin: (i32, i32),
    position: (i32, i32),
    scale: f32,
    phase_start: Instant,
    turn: Option<(Instant, f32)>,
    last_frame: Instant,
    dirty: bool,
}

impl Wheel {
    pub fn new(window: OverlayWindow) -> Result<Self> {
        let now = Instant::now();
        Ok(Self {
            window,
            canvas: Canvas::new()?,
            request: None,
            phase: Phase::Hidden,
            page: 0,
            pointer: (0.0, 0.0),
            selected: None,
            highlight: Vec::new(),
            progress: HashMap::new(),
            raw_seen: false,
            origin: (0, 0),
            position: (0, 0),
            scale: 1.0,
            phase_start: now,
            turn: None,
            last_frame: now,
            dirty: false,
        })
    }

    pub fn handle(&self) -> HWND {
        self.window.handle
    }

    pub fn is_open(&self) -> bool {
        self.phase == Phase::Open
    }

    fn size_px(&self, request: &WheelRequest) -> i32 {
        ((request.size + 2.0 * MARGIN) * self.scale).round() as i32
    }

    pub fn open(&mut self, request: WheelRequest) {
        if self.is_open() || request.pages.is_empty() {
            return;
        }
        self.origin = cursor();
        let monitor = monitor_at(self.origin);
        self.scale = monitor.scale;
        let center = if request.at_center {
            monitor.bounds.center()
        } else {
            self.origin
        };
        self.position = monitor.bounds.place_square(center, self.size_px(&request));
        self.page = request.first_page.min(request.pages.len() - 1);
        self.highlight = vec![0.0; request.pages[self.page].slices.len()];
        self.request = Some(request);
        self.pointer = (0.0, 0.0);
        self.selected = None;
        self.raw_seen = false;
        self.turn = None;
        self.phase = Phase::Open;
        self.phase_start = Instant::now();
        self.last_frame = self.phase_start;
        self.dirty = true;
        raw_input::start(self.window.handle);
    }

    /// Closes the wheel; with `choose` the sound under the pointer is returned.
    pub fn close(&mut self, choose: bool) -> Option<WheelResult> {
        if !self.is_open() {
            return None;
        }
        raw_input::stop();
        self.phase = Phase::Closing;
        self.phase_start = Instant::now();
        self.dirty = true;
        let request = self.request.as_ref()?;
        let page = request.pages.get(self.page)?;
        let slice = self.selected.and_then(|i| page.slices.get(i)?.as_ref());
        let first = &request.pages[request.first_page.min(request.pages.len() - 1)].board_id;
        Some(WheelResult {
            sound_id: slice.filter(|_| choose).map(|s| s.sound_id.clone()),
            board_id: (page.board_id != *first).then(|| page.board_id.clone()),
        })
    }

    /// Mouse movement in device units.
    pub fn move_raw(&mut self, dx: i32, dy: i32) {
        self.raw_seen = true;
        self.set_pointer((self.pointer.0 + dx as f32, self.pointer.1 + dy as f32));
    }

    /// Movement held back by the mouse hook, relative to the cursor's fixed position.
    pub fn move_blocked(&mut self, dx: i32, dy: i32) {
        if !self.raw_seen {
            let s = self.scale;
            self.set_pointer((
                self.pointer.0 + dx as f32 / s,
                self.pointer.1 + dy as f32 / s,
            ));
        }
    }

    fn follow_cursor(&mut self) {
        let now = cursor();
        let offset = (now.0 - self.origin.0, now.1 - self.origin.1);
        if offset != (0, 0) {
            self.set_pointer((offset.0 as f32 / self.scale, offset.1 as f32 / self.scale));
        }
    }

    fn set_pointer(&mut self, pointer: (f32, f32)) {
        let Some(request) = self.request.as_ref().filter(|_| self.phase == Phase::Open) else {
            return;
        };
        let pointer = clamp_length(pointer, request.size * 0.35);
        if pointer != self.pointer {
            self.pointer = pointer;
            self.dirty = true;
            self.select();
        }
    }

    fn select(&mut self) {
        let Some(request) = &self.request else { return };
        let count = request.pages[self.page].slices.len();
        self.selected = hit_test(self.pointer.0, self.pointer.1, count, DEAD_ZONE);
    }

    /// Scrolling towards the user shows the next page.
    pub fn scroll(&mut self, notches: i32) {
        let Some(request) = self.request.as_ref().filter(|_| self.phase == Phase::Open) else {
            return;
        };
        let count = request.pages.len() as i32;
        if count < 2 || notches == 0 {
            return;
        }
        self.page = (self.page as i32 - notches).rem_euclid(count) as usize;
        self.highlight = vec![0.0; request.pages[self.page].slices.len()];
        self.turn = Some((Instant::now(), 14.0 * notches.signum() as f32));
        self.dirty = true;
        self.select();
    }

    pub fn set_progress(&mut self, progress: HashMap<String, f32>) {
        if self.phase == Phase::Open && self.progress != progress {
            self.progress = progress;
            self.dirty = true;
        }
    }

    /// Draws if needed. Returns true while the next frame should follow at once.
    pub fn frame(&mut self) -> Result<bool> {
        if self.phase == Phase::Hidden {
            return Ok(false);
        }
        if self.phase == Phase::Open && !self.raw_seen {
            self.follow_cursor();
        }
        let now = Instant::now();
        let step = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        let mut moving = self.animate_highlight(step);

        let duration = if self.phase == Phase::Open {
            OPEN
        } else {
            CLOSE
        };
        let t = ratio(now, self.phase_start, duration);
        moving |= t < 1.0;
        let (opacity, zoom) = match self.phase {
            Phase::Closing => (1.0 - t.powi(3), 1.0 - 0.08 * t.powi(3)),
            _ => (ease_out(t), 0.88 + 0.12 * ease_out(t)),
        };
        if self.phase == Phase::Closing && t >= 1.0 {
            self.phase = Phase::Hidden;
            self.request = None;
            self.progress.clear();
            self.window.hide();
            return Ok(false);
        }
        let rotation = self.turn.map_or(0.0, |(start, angle)| {
            angle * (1.0 - ease_out(ratio(now, start, PAGE_TURN)))
        });
        if rotation == 0.0 {
            self.turn = None;
        } else {
            moving = true;
        }
        if moving || self.dirty {
            self.dirty = false;
            self.draw(zoom, rotation)?;
            self.window.present(&self.canvas, self.position, opacity)?;
        }
        Ok(moving)
    }

    /// Moves every slice's highlight towards its target; true while one still changes.
    fn animate_highlight(&mut self, step: f32) -> bool {
        let speed = 1.0 - (-HIGHLIGHT_SPEED * step).exp();
        let mut moving = false;
        for (i, value) in self.highlight.iter_mut().enumerate() {
            let target = if self.selected == Some(i) { 1.0 } else { 0.0 };
            if *value == target {
                continue;
            }
            *value += (target - *value) * speed;
            if (target - *value).abs() < 0.01 {
                *value = target;
            }
            moving = true;
        }
        moving
    }

    fn draw(&mut self, zoom: f32, rotation: f32) -> Result<()> {
        let Some(request) = &self.request else {
            return Ok(());
        };
        let page = &request.pages[self.page];
        let progress: Vec<_> = page
            .slices
            .iter()
            .map(|s| {
                s.as_ref()
                    .and_then(|s| self.progress.get(&s.sound_id).copied())
            })
            .collect();
        let frame = WheelFrame {
            page,
            page_index: self.page,
            page_count: request.pages.len(),
            size: request.size,
            selected: self.selected,
            highlight: &self.highlight,
            progress: &progress,
            pointer: self.pointer,
            cancel_text: &request.cancel_text,
            palette: Palette::new(request.light, request.accent),
        };
        let size = self.size_px(request);
        let half = size as f32 / 2.0;
        let transform = Matrix3x2::rotation(rotation)
            * Matrix3x2::scale(zoom * self.scale, zoom * self.scale)
            * Matrix3x2::translation(half, half);
        self.canvas
            .draw((size, size), transform, |c| wheel_view::draw(c, &frame))
    }
}

/// 0..=1: how much of `duration` has passed since `start`.
pub(super) fn ratio(now: Instant, start: Instant, duration: Duration) -> f32 {
    (now.duration_since(start).as_secs_f32() / duration.as_secs_f32()).min(1.0)
}

pub(super) fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}
