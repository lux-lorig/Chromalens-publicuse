//! The hyperpop critters: Mister Duck, a big duck who appears often and says sage advice or a
//! movie quote, and a dolphin that surfs the chromatogram trace now and then. They are drawn
//! procedurally on a foreground layer, so they never block clicks.

use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Shape, Stroke};
use std::f32::consts::PI;

/// What Mister Duck says: sage advice and short movie quotes, each with its source.
const LINES: [&str; 15] = [
    "Label every vial before\nyou forget which is which.",
    "A clean baseline makes\na clean answer.",
    "Check the blank before\nyou trust the peak.",
    "Rest your eyes now and then.\nThe peaks will wait.",
    "Save your work early,\nand often. Quack!",
    "Ask what each spectrum says\nbefore you name the compound.",
    "Here's looking at you, kid.\n- Casablanca (1942)",
    "May the Force be with you.\n- Star Wars (1977)",
    "I'll be back.\n- The Terminator (1984)",
    "Houston, we've had a problem.\n- Apollo 13 (1995)",
    "Toto, I've a feeling we're not\nin Kansas anymore.\n- The Wizard of Oz (1939)",
    "Just keep swimming.\n- Finding Nemo (2003)",
    "Life was like a box of chocolates.\n- Forrest Gump (1994)",
    "Go ahead, make my day.\n- Sudden Impact (1983)",
    "Carpe diem. Seize the day, boys.\n- Dead Poets Society (1989)",
];

/// Mister Duck is drawn this much bigger than the first design.
const DUCK_SCALE: f32 = 1.6;
/// How long Mister Duck stays on screen, in seconds.
const DUCK_STAY: f64 = 18.0;
/// The first visit comes this many seconds after start-up.
const DUCK_FIRST: f64 = 6.0;
/// Mister Duck says a new line this often while he is on screen.
const LINE_SECONDS: f64 = 6.0;

struct Dolphin {
    start: f64,
    duration: f64,
    left_to_right: bool,
}

struct Duck {
    start: f64,
    from_left: bool,
    first_line: usize,
}

/// The animated hyperpop characters.
pub struct Critters {
    /// The active run's chromatogram trace in screen coordinates, from the last frame drawn.
    pub trace: Vec<Pos2>,
    dolphin: Option<Dolphin>,
    duck: Option<Duck>,
    next_dolphin: f64,
    next_duck: f64,
    rng: u64,
}

impl Critters {
    pub fn new(seed: u64) -> Self {
        Self {
            trace: Vec::new(),
            dolphin: None,
            duck: None,
            next_dolphin: 12.0,
            next_duck: DUCK_FIRST,
            rng: seed | 1,
        }
    }

    /// A random number between 0 and 1.
    fn rand01(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng % 1_000_000) as f64 / 1_000_000.0
    }

    /// Makes Mister Duck appear straight away instead of after his first delay (`--duck`).
    pub fn with_duck_now(mut self, now: bool) -> Self {
        if now {
            self.next_duck = 0.0;
        }
        self
    }

    /// True while something is moving, so the window needs to keep repainting.
    pub fn is_animating(&self) -> bool {
        self.duck.is_some() || self.dolphin.is_some()
    }

    /// Retires finished critters and spawns new ones. Call once per frame in the hyperpop look.
    pub fn step(&mut self, now: f64) {
        if self.dolphin.as_ref().is_some_and(|d| now - d.start >= d.duration) {
            self.dolphin = None;
        }
        if self.duck.as_ref().is_some_and(|d| now - d.start >= DUCK_STAY) {
            self.duck = None;
        }

        // One dolphin at a time, and only once there is a trace to surf.
        if self.dolphin.is_none() && now >= self.next_dolphin {
            if self.trace.len() >= 2 {
                self.dolphin = Some(Dolphin {
                    start: now,
                    duration: 5.0 + 3.0 * self.rand01(),
                    left_to_right: self.rand01() < 0.5,
                });
                self.next_dolphin = now + 20.0 + 20.0 * self.rand01();
            } else {
                self.next_dolphin = now + 2.0;
            }
        }

        // Mister Duck: back again 25 to 40 seconds after each visit ends.
        if self.duck.is_none() && now >= self.next_duck {
            let first_line = (self.rand01() * LINES.len() as f64) as usize % LINES.len();
            self.duck = Some(Duck {
                start: now,
                from_left: self.rand01() < 0.5,
                first_line,
            });
            self.next_duck = now + DUCK_STAY + 25.0 + 15.0 * self.rand01();
        }
    }

    /// Paints the critters on top of the window. Never clickable.
    pub fn draw(&self, ctx: &egui::Context, now: f64) {
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("critters"),
        ));
        if let Some(d) = &self.dolphin {
            draw_dolphin(&painter, &self.trace, d, now);
        }
        if let Some(duck) = &self.duck {
            draw_duck(&painter, screen, duck, now);
        }
    }
}

/// A closed ellipse as points, centred on `c`.
fn ellipse(c: Pos2, rx: f32, ry: f32, n: usize) -> Vec<Pos2> {
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * 2.0 * PI;
            pos2(c.x + rx * a.cos(), c.y + ry * a.sin())
        })
        .collect()
}

/// Where the dolphin is at `t` (0 to 1): it follows the trace from left to right (or the other
/// way), leaping a little above it, as if surfing the peaks.
fn dolphin_point(trace: &[Pos2], t: f32, left_to_right: bool) -> Pos2 {
    let first = trace[0].x;
    let last = trace[trace.len() - 1].x;
    let x = if left_to_right {
        first + (last - first) * t
    } else {
        last + (first - last) * t
    };
    let leap = (t * 3.0 * PI).sin().max(0.0);
    pos2(x, trace_y(trace, x) - 8.0 - 26.0 * leap)
}

/// The height of the trace at screen x, interpolated between its points.
fn trace_y(trace: &[Pos2], x: f32) -> f32 {
    let i = trace.partition_point(|p| p.x < x);
    if i == 0 {
        return trace[0].y;
    }
    if i >= trace.len() {
        return trace[trace.len() - 1].y;
    }
    let (a, b) = (trace[i - 1], trace[i]);
    let u = if b.x > a.x { (x - a.x) / (b.x - a.x) } else { 0.0 };
    a.y + (b.y - a.y) * u
}

fn draw_dolphin(painter: &egui::Painter, trace: &[Pos2], d: &Dolphin, now: f64) {
    if trace.len() < 2 {
        return;
    }
    let t = ((now - d.start) / d.duration).clamp(0.0, 1.0) as f32;
    let dir: f32 = if d.left_to_right { 1.0 } else { -1.0 };

    // Tilt the dolphin along the direction it is moving (nose up when leaping).
    let ta = (t - 0.01).max(0.0);
    let pa = dolphin_point(trace, ta, d.left_to_right);
    let pb = dolphin_point(trace, ta + 0.01, d.left_to_right);
    let slope = ((pb.y - pa.y) / (pb.x - pa.x).abs().max(1e-3)).atan();
    let p = dolphin_point(trace, t, d.left_to_right);
    let rot = dir * slope;
    let (sin, cos) = rot.sin_cos();
    // Local dolphin space: nose at +x, back at -y. Mirror x when swimming left.
    let xf = |lx: f32, ly: f32| {
        let x = lx * dir;
        pos2(p.x + x * cos - ly * sin, p.y + x * sin + ly * cos)
    };

    let body = Color32::from_rgb(140, 110, 255);
    let belly = Color32::from_rgb(230, 215, 255);
    let dark = Color32::from_rgb(60, 30, 100);

    let body_pts: Vec<Pos2> = (0..18)
        .map(|i| {
            let a = i as f32 / 18.0 * 2.0 * PI;
            xf(22.0 * a.cos(), 8.0 * a.sin())
        })
        .collect();
    painter.add(Shape::convex_polygon(body_pts, body, Stroke::NONE));
    let belly_pts: Vec<Pos2> = (0..14)
        .map(|i| {
            let a = i as f32 / 14.0 * 2.0 * PI;
            xf(15.0 * a.cos(), 3.5 + 4.0 * a.sin())
        })
        .collect();
    painter.add(Shape::convex_polygon(belly_pts, belly, Stroke::NONE));

    // Tail flukes.
    for pts in [
        [(-18.0_f32, -1.0_f32), (-32.0, -10.0), (-28.0, 0.0)],
        [(-18.0, 1.0), (-32.0, 10.0), (-28.0, 0.0)],
    ] {
        let tri: Vec<Pos2> = pts.iter().map(|&(x, y)| xf(x, y)).collect();
        painter.add(Shape::convex_polygon(tri, body, Stroke::NONE));
    }
    // Dorsal fin and flipper.
    let fin: Vec<Pos2> = [(2.0_f32, -7.0_f32), (7.0, -16.0), (11.0, -6.0)]
        .iter()
        .map(|&(x, y)| xf(x, y))
        .collect();
    painter.add(Shape::convex_polygon(fin, body, Stroke::NONE));
    let flipper: Vec<Pos2> = [(4.0_f32, 4.0_f32), (0.0, 11.0), (9.0, 5.0)]
        .iter()
        .map(|&(x, y)| xf(x, y))
        .collect();
    painter.add(Shape::convex_polygon(flipper, body, Stroke::NONE));
    // Eye and a happy little smile.
    painter.circle_filled(xf(13.0, -2.0), 1.8_f32, dark);
    painter.line_segment([xf(16.0, 2.0), xf(20.0, 1.0)], Stroke::new(1.0_f32, dark));
}

/// The line Mister Duck is saying at `now`: it changes every `LINE_SECONDS`.
fn duck_line(duck: &Duck, now: f64) -> &'static str {
    let slot = ((now - duck.start) / LINE_SECONDS).floor().max(0.0) as usize;
    LINES[(duck.first_line + slot) % LINES.len()]
}

/// Mister Duck: a big yellow duck that slides up from the bottom edge, bobs while he talks, and
/// says a line of sage advice or a movie quote in a speech bubble.
fn draw_duck(painter: &egui::Painter, screen: Rect, duck: &Duck, now: f64) {
    let age = now - duck.start;
    let t_in = (age / 0.8).clamp(0.0, 1.0) as f32;
    let t_out = ((DUCK_STAY - age) / 0.8).clamp(0.0, 1.0) as f32;
    let rise = (1.0 - t_in.min(t_out)) * 150.0;
    let bob = (now as f32 * 2.6).sin() * 3.0;
    let flap = (now as f32 * 6.0).sin();
    let dir: f32 = if duck.from_left { 1.0 } else { -1.0 };
    let x = if duck.from_left {
        screen.left() + 170.0
    } else {
        screen.right() - 170.0
    };
    let c = pos2(x, screen.bottom() - 170.0 + rise + bob);
    let s = DUCK_SCALE;
    // Points given in the first design's units, mirrored and scaled around the duck.
    let p = |dx: f32, dy: f32| pos2(c.x + dir * dx * s, c.y + dy * s);

    let yellow = Color32::from_rgb(255, 225, 90);
    let deep_yellow = Color32::from_rgb(230, 180, 40);
    let orange = Color32::from_rgb(255, 140, 40);
    let dark = Color32::from_rgb(60, 30, 80);

    // Feet.
    for fx in [-8.0_f32, 8.0] {
        painter.line_segment(
            [p(fx, 20.0), p(fx, 30.0)],
            Stroke::new(3.0 * s, orange),
        );
    }
    // Tail, body and wing.
    painter.add(Shape::convex_polygon(
        vec![p(-32.0, -4.0), p(-44.0, -14.0), p(-42.0, 4.0)],
        deep_yellow,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        ellipse(c, 34.0 * s, 22.0 * s, 28),
        yellow,
        Stroke::new(1.5 * s, deep_yellow),
    ));
    painter.add(Shape::convex_polygon(
        ellipse(p(-4.0, 2.0), 18.0 * s, (11.0 + flap * 1.5) * s, 18),
        Color32::from_rgb(250, 200, 60),
        Stroke::NONE,
    ));

    // Head, eye, blush and bill.
    let head = p(18.0, -26.0);
    painter.add(Shape::convex_polygon(
        ellipse(head, 16.0 * s, 16.0 * s, 24),
        yellow,
        Stroke::new(1.5 * s, deep_yellow),
    ));
    painter.circle_filled(p(24.0, -30.0), 2.6 * s, dark);
    painter.circle_filled(
        p(26.0, -20.0),
        3.5 * s,
        Color32::from_rgba_unmultiplied(255, 120, 170, 180),
    );
    painter.add(Shape::convex_polygon(
        vec![p(31.0, -29.0), p(47.0, -25.0), p(31.0, -21.0)],
        orange,
        Stroke::NONE,
    ));

    // Speech bubble above and to the side of the duck, with a pointer down to his head.
    let bubble = Rect::from_center_size(pos2(c.x + dir * 130.0, c.y - 133.0), vec2(300.0, 92.0));
    let pink = Color32::from_rgb(255, 120, 200);
    let tip = pos2(head.x, head.y - 16.0 * s - 4.0);
    painter.add(Shape::convex_polygon(
        vec![
            pos2(head.x - dir * 10.0, bubble.bottom() - 1.0),
            pos2(head.x + dir * 12.0, bubble.bottom() - 1.0),
            tip,
        ],
        Color32::WHITE,
        Stroke::new(1.5_f32, pink),
    ));
    painter.rect(
        bubble,
        egui::Rounding::same(14.0),
        Color32::WHITE,
        Stroke::new(1.5_f32, pink),
    );
    painter.text(
        pos2(bubble.center().x, bubble.top() + 12.0),
        egui::Align2::CENTER_CENTER,
        "Mister Duck says:",
        egui::FontId::proportional(13.0),
        Color32::from_rgb(255, 60, 170),
    );
    painter.text(
        pos2(bubble.center().x, bubble.center().y + 10.0),
        egui::Align2::CENTER_CENTER,
        duck_line(duck, now),
        egui::FontId::proportional(14.0),
        Color32::from_rgb(90, 30, 90),
    );
}
