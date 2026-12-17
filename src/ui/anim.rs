use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub enum Curve {
    FluentEaseOut,
    EaseInOut,
    FastExit,
    Linear,
}

pub fn eval_curve(t: f32, curve: Curve) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 || t >= 1.0 {
        return t;
    }
    let (x1, y1, x2, y2) = match curve {
        Curve::Linear => return t,
        Curve::FluentEaseOut => (0.1, 0.9, 0.2, 1.0),
        Curve::EaseInOut => (0.42, 0.0, 0.58, 1.0),
        Curve::FastExit => (0.4, 0.0, 0.9, 0.45),
    };
    solve_cubic_bezier(t, x1, y1, x2, y2)
}

fn cubic(a: f32, b: f32, t: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
}

pub fn cubic_bezier_y(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0 || x >= 1.0 {
        return x;
    }
    solve_cubic_bezier(x, x1, y1, x2, y2)
}

fn solve_cubic_bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    for _ in 0..14 {
        let mid = 0.5 * (lo + hi);
        if cubic(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    cubic(y1, y2, 0.5 * (lo + hi))
}

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub start: Instant,
    pub delay_ms: u64,
    pub duration_ms: u64,
    pub curve: Curve,
}

impl Tween {
    pub fn settled(val: f32) -> Self {
        Self {
            from: val,
            to: val,
            start: Instant::now(),
            delay_ms: 0,
            duration_ms: 0,
            curve: Curve::Linear,
        }
    }

    pub fn new(from: f32, to: f32, delay_ms: u64, duration_ms: u64, curve: Curve) -> Self {
        Self {
            from,
            to,
            start: Instant::now(),
            delay_ms,
            duration_ms,
            curve,
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        if self.duration_ms == 0 {
            return self.to;
        }
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0;
        if elapsed <= self.delay_ms as f32 {
            return self.from;
        }
        let prog = ((elapsed - self.delay_ms as f32) / self.duration_ms as f32).clamp(0.0, 1.0);
        let eased = eval_curve(prog, self.curve);
        self.from + (self.to - self.from) * eased
    }

    pub fn is_active(&self, now: Instant) -> bool {
        if self.duration_ms == 0 || (self.from - self.to).abs() < 1e-4 {
            return false;
        }
        let total = Duration::from_millis(self.delay_ms + self.duration_ms);
        now.saturating_duration_since(self.start) < total
    }
}

/// WinUI 3 staggered vertical entrance (48px upward slide 340ms + opacity 220ms, 45ms stagger)
pub fn stagger_entrance(now: Instant, start: Instant, step: usize) -> (f32, f32) {
    let delay = (step.min(8) as f32) * 0.045;
    let elapsed = now.saturating_duration_since(start).as_secs_f32() - delay;
    if elapsed <= 0.0 {
        return (44.0, 0.0);
    }
    let tp = (elapsed / 0.34).clamp(0.0, 1.0);
    let op = (elapsed / 0.22).clamp(0.0, 1.0);
    let dy = 44.0 * (1.0 - eval_curve(tp, Curve::FluentEaseOut));
    let alpha = eval_curve(op, Curve::FluentEaseOut);
    (dy, alpha)
}

pub fn is_stagger_active(now: Instant, start: Instant) -> bool {
    now.saturating_duration_since(start) < Duration::from_millis(740)
}

#[derive(Clone, Copy, Debug)]
pub struct PopupAnim {
    pub open: bool,
    pub opacity: Tween,
    pub progress: Tween,
}

impl Default for PopupAnim {
    fn default() -> Self {
        Self {
            open: false,
            opacity: Tween::settled(0.0),
            progress: Tween::settled(0.0),
        }
    }
}

impl PopupAnim {
    pub fn open_now(&mut self, now: Instant) {
        if self.open {
            return;
        }
        self.open = true;
        let cur_op = self.opacity.value(now);
        let cur_p = self.progress.value(now);
        self.opacity = Tween::new(cur_op, 1.0, 0, 160, Curve::FluentEaseOut);
        self.progress = Tween::new(cur_p, 1.0, 0, 210, Curve::FluentEaseOut);
    }

    pub fn close_now(&mut self, now: Instant) {
        if !self.open {
            return;
        }
        self.open = false;
        let cur_op = self.opacity.value(now);
        let cur_p = self.progress.value(now);
        self.opacity = Tween::new(cur_op, 0.0, 0, 130, Curve::FastExit);
        self.progress = Tween::new(cur_p, 0.0, 0, 130, Curve::FastExit);
    }

    pub fn is_visible(&self, now: Instant) -> bool {
        self.open || self.opacity.value(now) > 0.01
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        self.opacity.is_active(now) || self.progress.is_active(now)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrowlKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct GrowlToast {
    pub id: u64,
    pub kind: GrowlKind,
    pub title: String,
    pub message: String,
    pub prev_kind: Option<GrowlKind>,
    pub prev_title: String,
    pub prev_message: String,
    pub switch_at: Option<Instant>,
    pub created: Instant,
    pub remaining_ms: u64,
    pub last_tick: Instant,
    pub last_rect: Option<(f32, f32, f32, f32)>,
    pub closing: bool,
    pub close_start: Instant,
    pub close_duration_ms: u64,
}

pub struct GrowlStack {
    next_id: u64,
    pub items: Vec<GrowlToast>,
}

impl Default for GrowlStack {
    fn default() -> Self {
        Self {
            next_id: 1,
            items: Vec::new(),
        }
    }
}

impl GrowlStack {
    pub fn push(&mut self, kind: GrowlKind, title: &str, message: &str) {
        let now = Instant::now();
        if let Some(existing) = self.items.iter_mut().find(|t| !t.closing) {
            existing.prev_kind = Some(existing.kind);
            existing.prev_title = std::mem::take(&mut existing.title);
            existing.prev_message = std::mem::take(&mut existing.message);
            existing.switch_at = Some(now);
            existing.kind = kind;
            existing.title = title.to_string();
            existing.message = message.to_string();
            existing.remaining_ms = 4200;
            existing.last_tick = now;
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.items.insert(
            0,
            GrowlToast {
                id,
                kind,
                title: title.to_string(),
                message: message.to_string(),
                prev_kind: None,
                prev_title: String::new(),
                prev_message: String::new(),
                switch_at: None,
                created: now,
                remaining_ms: 4200,
                last_tick: now,
                last_rect: None,
                closing: false,
                close_start: now,
                close_duration_ms: 500,
            },
        );
        if self.items.len() > 3 {
            self.items.truncate(3);
        }
    }

    pub fn dismiss(&mut self, id: u64) {
        let now = Instant::now();
        if let Some(t) = self.items.iter_mut().find(|t| t.id == id && !t.closing) {
            t.closing = true;
            t.close_start = now;
            t.close_duration_ms = 450;
        }
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        self.items.iter().any(|t| {
            t.closing
                || now.saturating_duration_since(t.created) < Duration::from_millis(320)
                || t.switch_at
                    .is_some_and(|s| now.saturating_duration_since(s) < Duration::from_millis(280))
        })
    }

    pub fn tick(&mut self, now: Instant, pointer: Option<(f32, f32)>) -> bool {
        let mut animating = false;
        for t in &mut self.items {
            let dt_ms = now.saturating_duration_since(t.last_tick).as_millis() as u64;
            t.last_tick = now;
            let hovered = match (pointer, t.last_rect) {
                (Some((px, py)), Some((rx, ry, rw, rh))) => {
                    px >= rx && px <= rx + rw && py >= ry && py <= ry + rh
                }
                _ => false,
            };
            if !t.closing && !hovered {
                t.remaining_ms = t.remaining_ms.saturating_sub(dt_ms);
                if t.remaining_ms == 0 {
                    t.closing = true;
                    t.close_start = now;
                    t.close_duration_ms = 500;
                }
            }
            if t.closing {
                animating = true;
            } else if now.saturating_duration_since(t.created) < Duration::from_millis(320)
                || t.switch_at
                    .is_some_and(|s| now.saturating_duration_since(s) < Duration::from_millis(280))
            {
                animating = true;
            }
        }
        self.items.retain(|t| {
            !t.closing
                || now.saturating_duration_since(t.close_start)
                    < Duration::from_millis(t.close_duration_ms.max(1))
        });
        animating
    }
}
