//! The two looks. Hyperpop is bubblegum pink, violet and sparkles, with a bubble cursor,
//! rainbows and cats. Calm is one purple family, the colour of the logo, for easy reading.

use eframe::egui;
use egui::Color32;
use std::sync::atomic::{AtomicBool, Ordering};

/// Colours the chromatogram and spectrum drawings use.
#[derive(Clone, Copy)]
pub struct Colors {
    pub paper: Color32,
    pub peak: Color32,
    pub selected: Color32,
    pub cursor: Color32,
    pub axis: Color32,
    pub text: Color32,
    pub band: Color32,
    pub band_stroke: Color32,
    pub peak_band: Color32,
    /// Colours for overlaid runs and spectra, in the order they were ticked.
    pub palette: [Color32; 6],
}

pub const HYPERPOP: Colors = Colors {
    paper: Color32::from_rgb(255, 246, 252),
    peak: Color32::from_rgb(130, 60, 255),
    selected: Color32::from_rgb(255, 150, 30),
    cursor: Color32::from_rgb(0, 200, 235),
    axis: Color32::from_rgb(170, 120, 170),
    text: Color32::from_rgb(90, 30, 90),
    band: Color32::from_rgba_premultiplied(45, 11, 31, 45),
    band_stroke: Color32::from_rgb(255, 60, 178),
    peak_band: Color32::from_rgba_premultiplied(31, 14, 60, 60),
    palette: [
        Color32::from_rgb(255, 60, 178),
        Color32::from_rgb(130, 60, 255),
        Color32::from_rgb(0, 200, 235),
        Color32::from_rgb(255, 150, 30),
        Color32::from_rgb(120, 230, 90),
        Color32::from_rgb(255, 120, 200),
    ],
};

/// Calm uses the Phoebe palette: warm cream and tan paper, with umber, bronze and oxblood
/// accents. Light tints of the cream make the panels; the palette colours mark the data.
pub const CALM: Colors = Colors {
    paper: Color32::from_rgb(250, 248, 242),
    peak: Color32::from_rgb(74, 55, 45),
    selected: Color32::from_rgb(161, 121, 81),
    cursor: Color32::from_rgb(195, 168, 121),
    axis: Color32::from_rgb(158, 143, 113),
    text: Color32::from_rgb(22, 16, 18),
    band: Color32::from_rgba_premultiplied(46, 40, 28, 60),
    band_stroke: Color32::from_rgb(161, 121, 81),
    peak_band: Color32::from_rgba_premultiplied(12, 3, 5, 40),
    palette: [
        Color32::from_rgb(75, 21, 30),
        Color32::from_rgb(121, 95, 72),
        Color32::from_rgb(161, 121, 81),
        Color32::from_rgb(195, 168, 121),
        Color32::from_rgb(158, 143, 113),
        Color32::from_rgb(43, 17, 24),
    ],
};

static HYPERPOP_ON: AtomicBool = AtomicBool::new(true);

pub fn set_hyperpop(on: bool) {
    HYPERPOP_ON.store(on, Ordering::Relaxed);
}

pub fn hyperpop() -> bool {
    HYPERPOP_ON.load(Ordering::Relaxed)
}

/// The colours of the look currently chosen.
pub fn colors() -> Colors {
    if hyperpop() {
        HYPERPOP
    } else {
        CALM
    }
}

/// egui widget and panel styling for the look currently chosen.
pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    if hyperpop() {
        v.panel_fill = Color32::from_rgb(255, 240, 250);
        v.window_fill = Color32::from_rgb(255, 246, 252);
        v.extreme_bg_color = Color32::from_rgb(255, 250, 254);
        v.faint_bg_color = Color32::from_rgb(255, 228, 246);
        v.override_text_color = Some(Color32::from_rgb(72, 18, 78));
        v.hyperlink_color = Color32::from_rgb(130, 60, 255);
        v.selection.bg_fill = Color32::from_rgb(255, 120, 200);
        v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(110, 20, 100));
        set_widgets(
            &mut v,
            Color32::from_rgb(255, 214, 240),
            Color32::from_rgb(255, 176, 226),
            Color32::from_rgb(255, 120, 200),
        );
    } else {
        v.panel_fill = Color32::from_rgb(230, 225, 207);
        v.window_fill = Color32::from_rgb(239, 235, 221);
        v.extreme_bg_color = Color32::from_rgb(250, 248, 242);
        v.faint_bg_color = Color32::from_rgb(221, 213, 190);
        v.override_text_color = Some(Color32::from_rgb(22, 16, 18));
        v.hyperlink_color = Color32::from_rgb(75, 21, 30);
        v.selection.bg_fill = Color32::from_rgb(195, 168, 121);
        v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(43, 28, 29));
        set_widgets(
            &mut v,
            Color32::from_rgb(221, 213, 190),
            Color32::from_rgb(205, 194, 159),
            Color32::from_rgb(195, 168, 121),
        );
        // Calm shapes are soft and rounded, with thin outlines.
        let round = egui::Rounding::same(8.0);
        v.window_rounding = egui::Rounding::same(12.0);
        v.menu_rounding = egui::Rounding::same(8.0);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.rounding = round;
            w.bg_stroke = egui::Stroke::new(0.75_f32, Color32::from_rgb(161, 121, 81));
        }
    }
    v
}

fn set_widgets(v: &mut egui::Visuals, idle: Color32, hover: Color32, active: Color32) {
    for w in [&mut v.widgets.inactive, &mut v.widgets.noninteractive] {
        w.weak_bg_fill = idle;
        w.bg_fill = idle;
    }
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.hovered.bg_fill = hover;
    v.widgets.active.weak_bg_fill = active;
    v.widgets.active.bg_fill = active;
}
