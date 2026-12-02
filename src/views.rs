//! Drawing and mouse handling for the chromatogram, the mass spectrum, the ion table and
//! the peak table. Colours come from the look currently chosen (see theme.rs).

use crate::agilent::MsScan;
use crate::data::{nearest_index, Peak, Run};
use crate::theme;
use eframe::egui;
use std::cmp::Ordering;

/// How many decimals m/z values show: 2 for GC-MS files, 4 for Orbitrap RAW files.
static MZ_DECIMALS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(2);

/// The number of decimals m/z values are shown with (2 or 4).
pub fn mz_decimals() -> usize {
    MZ_DECIMALS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Sets the number of decimals m/z values are shown with.
pub fn set_mz_decimals(n: usize) {
    MZ_DECIMALS.store(n.clamp(0, 6), std::sync::atomic::Ordering::Relaxed);
}

/// What the person did on the chromatogram this frame.
#[derive(Default)]
pub struct ChromaEvents {
    /// A click: the index of the nearest point in the active run.
    pub clicked: Option<usize>,
    /// A range drawn by hand while integrating: start and end point indices in the active run.
    pub drawn: Option<(usize, usize)>,
    /// The active run's trace as drawn on screen (used by the hyperpop dolphins).
    pub trace: Vec<egui::Pos2>,
}

/// What the person did on the peak table this frame.
pub enum PeakAction {
    None,
    Select(usize),
    Delete(usize),
}

// ---- shared zoom and pan helpers -------------------------------------------------------

/// Zooms a range by `factor` (below 1 zooms in), keeping the point at `frac` (0..1 across
/// the plot) fixed under the pointer.
fn zoom_range(lo: f64, hi: f64, full: (f64, f64), min_span: f64, frac: f64, factor: f64) -> (f64, f64) {
    let (full_lo, full_hi) = full;
    let full_span = (full_hi - full_lo).max(1e-9);
    let span = ((hi - lo) * factor).clamp(min_span.min(full_span), full_span);
    let center = lo + (hi - lo) * frac;
    let mut nlo = center - span * frac;
    if nlo < full_lo {
        nlo = full_lo;
    }
    let mut nhi = nlo + span;
    if nhi > full_hi {
        nhi = full_hi;
        nlo = nhi - span;
    }
    (nlo, nhi)
}

/// Shifts a range by `shift`, staying inside the full range.
fn pan_range(lo: f64, hi: f64, full: (f64, f64), shift: f64) -> (f64, f64) {
    let span = hi - lo;
    let nlo = (lo + shift).clamp(full.0, (full.1 - span).max(full.0));
    (nlo, nlo + span)
}

/// Mouse-wheel or trackpad zoom for this frame; 1.0 when there is no zoom input.
fn wheel_factor(ui: &egui::Ui) -> f64 {
    let (scroll, pinch) = ui.input(|i| (i.raw_scroll_delta.y, i.zoom_delta()));
    if (pinch - 1.0).abs() > 1e-4 {
        1.0 / pinch as f64
    } else if scroll.abs() > 0.0 {
        (-(scroll as f64) * 0.0015).exp()
    } else {
        1.0
    }
}

/// `None` when a range shows the whole axis, so the view can be reset.
fn view_or_none(lo: f64, hi: f64, full: (f64, f64)) -> Option<(f64, f64)> {
    if (lo - full.0).abs() < 1e-9 && (hi - full.1).abs() < 1e-9 {
        None
    } else {
        Some((lo, hi))
    }
}

/// A round tick spacing giving about six labels across `span`.
fn nice_step(span: f64) -> f64 {
    let raw = (span / 6.0).max(1e-9);
    let mag = 10f64.powf(raw.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if raw <= mag * m {
            return mag * m;
        }
    }
    mag * 10.0
}

fn axis_label_decimals(step: f64) -> usize {
    if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else {
        2
    }
}

/// Names drawn in the top-right corner of a panel, one per line, in their colours.
fn draw_top_right_names(
    painter: &egui::Painter,
    rect: egui::Rect,
    names: &[(String, egui::Color32)],
    top_offset: f32,
) {
    for (k, (name, col)) in names.iter().enumerate() {
        painter.text(
            egui::pos2(rect.right() - 8.0, rect.top() + top_offset + 16.0 * k as f32),
            egui::Align2::RIGHT_TOP,
            name,
            egui::FontId::proportional(12.0),
            *col,
        );
    }
}

// ---- chromatogram ------------------------------------------------------------------------

/// Draws every run in `series` as an overlaid trace, with the active run's peaks and cursor.
/// Scroll zooms, right-drag zooms to a band, drag pans. While integrating, drag draws a peak.
pub fn draw_chromatogram(
    ui: &mut egui::Ui,
    series: &[(&Run, egui::Color32)],
    active: &Run,
    peaks: &[Peak],
    selected: Option<usize>,
    cursor: Option<usize>,
    marks: &[usize],
    view: &mut Option<(f64, f64)>,
    zoom_band: &mut Option<(f32, f32)>,
    integrating: bool,
    peak_band: &mut Option<(f32, f32)>,
) -> ChromaEvents {
    let c = theme::colors();
    let mut events = ChromaEvents::default();
    let (response, painter) =
        ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
    let rect = response.rect;
    painter.rect_filled(rect, 4.0, c.paper);

    let plot = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 64.0, rect.top() + 14.0),
        egui::pos2(rect.right() - 16.0, rect.bottom() - 40.0),
    );
    let full_lo = series
        .iter()
        .map(|(r, _)| r.points[0].rt)
        .fold(f64::INFINITY, f64::min);
    let full_hi = series
        .iter()
        .map(|(r, _)| r.points[r.points.len() - 1].rt)
        .fold(f64::NEG_INFINITY, f64::max)
        .max(full_lo + 1e-6);
    let full = (full_lo, full_hi);
    let (mut lo, mut hi) = view.unwrap_or(full);

    if response.hovered() {
        let factor = wheel_factor(ui);
        if factor != 1.0 {
            if let Some(pos) = response.hover_pos() {
                let frac = ((pos.x - plot.left()) / plot.width()).clamp(0.0, 1.0) as f64;
                (lo, hi) = zoom_range(lo, hi, full, 0.02, frac, factor);
            }
        }
    }

    // Left-drag pans, unless it is integrating a peak.
    if !integrating && response.dragged_by(egui::PointerButton::Primary) {
        let dx = response.drag_delta().x as f64;
        let shift = -dx / plot.width() as f64 * (hi - lo);
        (lo, hi) = pan_range(lo, hi, full, shift);
    }

    // While integrating, a left-drag band becomes a peak when released.
    if integrating {
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(press) = ui.input(|i| i.pointer.press_origin()) {
                *peak_band = Some((press.x, press.x));
            }
        }
        if response.dragged_by(egui::PointerButton::Primary) {
            if let (Some(band), Some(pos)) = (peak_band.as_mut(), response.interact_pointer_pos()) {
                band.1 = pos.x;
            }
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            if let Some((a, b)) = peak_band.take() {
                let x0 = a.min(b).max(plot.left());
                let x1 = a.max(b).min(plot.right());
                if x1 - x0 > 4.0 {
                    let current = hi - lo;
                    let t0 = lo + ((x0 - plot.left()) / plot.width()) as f64 * current;
                    let t1 = lo + ((x1 - plot.left()) / plot.width()) as f64 * current;
                    let s = nearest_index(&active.points, t0);
                    let e = nearest_index(&active.points, t1);
                    if e > s + 1 {
                        events.drawn = Some((s, e));
                    }
                }
            }
        }
    }

    // Right-drag draws a band; releasing it zooms to that time range.
    if response.drag_started_by(egui::PointerButton::Secondary) {
        if let Some(press) = ui.input(|i| i.pointer.press_origin()) {
            *zoom_band = Some((press.x, press.x));
        }
    }
    if response.dragged_by(egui::PointerButton::Secondary) {
        if let (Some(band), Some(pos)) = (zoom_band.as_mut(), response.interact_pointer_pos()) {
            band.1 = pos.x;
        }
    }
    if response.drag_stopped_by(egui::PointerButton::Secondary) {
        if let Some((a, b)) = zoom_band.take() {
            let x0 = a.min(b).max(plot.left());
            let x1 = a.max(b).min(plot.right());
            if x1 - x0 > 4.0 {
                let current = hi - lo;
                let t0 = lo + ((x0 - plot.left()) / plot.width()) as f64 * current;
                let t1 = lo + ((x1 - plot.left()) / plot.width()) as f64 * current;
                lo = t0.max(full_lo);
                hi = t1.min(full_hi);
            }
        }
    }

    // Double-click resets the zoom.
    if response.double_clicked() {
        lo = full_lo;
        hi = full_hi;
    }
    *view = view_or_none(lo, hi, full);

    // Only the visible slices are drawn, with one vertical scale for all runs.
    let span = (hi - lo).max(1e-9);
    let mut y_max = 1.0_f64;
    let mut slices: Vec<(usize, usize, &Run, egui::Color32)> = Vec::new();
    for (run, col) in series {
        let i0 = run.points.partition_point(|p| p.rt < lo).saturating_sub(1);
        let i1 = (run.points.partition_point(|p| p.rt <= hi) + 1).min(run.points.len());
        for p in &run.points[i0..i1] {
            y_max = y_max.max(p.y);
        }
        slices.push((i0, i1, run, *col));
    }
    let x_of = |t: f64| plot.left() + ((t - lo) / span) as f32 * plot.width();
    let y_of = |y: f64| plot.bottom() - (y / y_max) as f32 * plot.height();

    let axis = egui::Stroke::new(1.0_f32, c.axis);
    let font = egui::FontId::proportional(12.0);
    painter.line_segment([plot.left_bottom(), plot.right_bottom()], axis);
    painter.line_segment([plot.left_top(), plot.left_bottom()], axis);
    let step = nice_step(span);
    let decimals = axis_label_decimals(step);
    let mut t = (lo / step).ceil() * step;
    while t <= hi {
        let x = x_of(t);
        painter.line_segment(
            [egui::pos2(x, plot.bottom()), egui::pos2(x, plot.bottom() + 4.0)],
            axis,
        );
        painter.text(
            egui::pos2(x, plot.bottom() + 6.0),
            egui::Align2::CENTER_TOP,
            format!("{t:.decimals$}"),
            font.clone(),
            c.text,
        );
        t += step;
    }
    for k in 0..=5 {
        let yv = y_max * k as f64 / 5.0;
        painter.text(
            egui::pos2(plot.left() - 6.0, y_of(yv)),
            egui::Align2::RIGHT_CENTER,
            format!("{yv:.0}"),
            font.clone(),
            c.text,
        );
    }
    painter.text(
        egui::pos2(plot.center().x, rect.bottom() - 4.0),
        egui::Align2::CENTER_BOTTOM,
        "Retention time (min)",
        font.clone(),
        c.text,
    );
    let hint = if integrating {
        "Integrating: drag across a peak on the chromatogram · Esc cancels"
    } else {
        "Click: set time point · Scroll: zoom · Right-drag: zoom to band · Drag: pan · Double-click: reset"
    };
    painter.text(
        egui::pos2(plot.left() + 4.0, rect.top() + 2.0),
        egui::Align2::LEFT_TOP,
        hint,
        egui::FontId::proportional(11.0),
        c.axis,
    );
    // Names of the runs drawn, top right, in their colours.
    let names: Vec<(String, egui::Color32)> = series
        .iter()
        .map(|(r, col)| (r.name.clone(), *col))
        .collect();
    draw_top_right_names(&painter, rect, &names, 24.0);

    for (i0, i1, run, col) in &slices {
        let trace: Vec<egui::Pos2> = run.points[*i0..*i1]
            .iter()
            .map(|p| egui::pos2(x_of(p.rt), y_of(p.y)))
            .collect();
        if std::ptr::eq(*run, active) {
            events.trace = trace.clone();
        }
        painter.add(egui::Shape::line(trace, egui::Stroke::new(1.3_f32, *col)));
    }

    // Peaks of the active run, drawn over its trace, labelled with retention time.
    let (ai0, ai1) = slices
        .iter()
        .find(|(_, _, r, _)| std::ptr::eq(*r, active))
        .map(|(a, b, _, _)| (*a, *b))
        .unwrap_or((0, 0));
    for (i, p) in peaks.iter().enumerate() {
        if ai1 == 0 || p.end < ai0 || p.start >= ai1 {
            continue;
        }
        let col = if selected == Some(i) { c.selected } else { c.peak };
        let segment: Vec<egui::Pos2> = active.points[p.start.max(ai0)..=p.end.min(ai1 - 1)]
            .iter()
            .map(|q| egui::pos2(x_of(q.rt), y_of(q.y)))
            .collect();
        painter.add(egui::Shape::line(segment, egui::Stroke::new(2.0_f32, col)));
        painter.text(
            egui::pos2(
                x_of(active.points[p.apex].rt),
                (y_of(active.points[p.apex].y) - 4.0).max(plot.top() + 30.0),
            ),
            egui::Align2::CENTER_BOTTOM,
            format!("{:.3} min", active.points[p.apex].rt),
            egui::FontId::proportional(12.0),
            col,
        );
    }

    // Bands being drawn.
    if let Some((a, b)) = *zoom_band {
        let band = egui::Rect::from_min_max(
            egui::pos2(a.min(b), plot.top()),
            egui::pos2(a.max(b), plot.bottom()),
        );
        painter.rect_filled(band, 0.0, c.band);
        painter.rect_stroke(band, 0.0, egui::Stroke::new(1.0_f32, c.band_stroke));
    }
    if let Some((a, b)) = *peak_band {
        let band = egui::Rect::from_min_max(
            egui::pos2(a.min(b), plot.top()),
            egui::pos2(a.max(b), plot.bottom()),
        );
        painter.rect_filled(band, 0.0, c.peak_band);
        painter.rect_stroke(band, 0.0, egui::Stroke::new(1.0_f32, c.peak));
    }

    // Hover line with a live time readout.
    if response.hovered() && !response.dragged() {
        if let Some(pos) = response.hover_pos() {
            if plot.contains(pos) {
                let t = lo + ((pos.x - plot.left()) / plot.width()) as f64 * span;
                painter.line_segment(
                    [egui::pos2(pos.x, plot.top()), egui::pos2(pos.x, plot.bottom())],
                    egui::Stroke::new(1.0_f32, c.axis),
                );
                painter.text(
                    egui::pos2(pos.x + 4.0, plot.bottom() - 4.0),
                    egui::Align2::LEFT_BOTTOM,
                    format!("{t:.3} min"),
                    egui::FontId::proportional(11.0),
                    c.text,
                );
            }
        }
    }

    // The cursor: the time point whose mass spectrum is shown.
    if let Some(cur) = cursor {
        if let Some(p) = active.points.get(cur) {
            if p.rt >= lo && p.rt <= hi {
                let x = x_of(p.rt);
                painter.line_segment(
                    [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
                    egui::Stroke::new(2.0_f32, c.cursor),
                );
                painter.text(
                    egui::pos2(x + 4.0, plot.top() + 2.0),
                    egui::Align2::LEFT_TOP,
                    format!("{:.3} min", p.rt),
                    egui::FontId::proportional(12.0),
                    c.cursor,
                );
            }
        }
    }

    // Marked spots: a small triangle on the baseline with its number, M1, M2, ...
    for (k, &idx) in marks.iter().enumerate() {
        if let Some(p) = active.points.get(idx) {
            if p.rt >= lo && p.rt <= hi {
                let x = x_of(p.rt);
                let base = plot.bottom();
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        egui::pos2(x, base),
                        egui::pos2(x - 6.0, base - 9.0),
                        egui::pos2(x + 6.0, base - 9.0),
                    ],
                    c.selected,
                    egui::Stroke::NONE,
                ));
                painter.text(
                    egui::pos2(x, base - 11.0),
                    egui::Align2::CENTER_BOTTOM,
                    format!("M{}", k + 1),
                    egui::FontId::proportional(11.0),
                    c.selected,
                );
            }
        }
    }

    if !integrating && response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            if plot.contains(pos) {
                let t = lo + ((pos.x - plot.left()) / plot.width()) as f64 * span;
                events.clicked = Some(nearest_index(&active.points, t));
            }
        }
    }
    events
}

// ---- mass spectra ------------------------------------------------------------------------

/// Draws the spectra as sticks. Each spectrum is scaled to its own base peak; the y-axis
/// has headroom above the tallest visible ion. Zoom and pan work along the m/z axis.
/// `overlays` holds (spectrum, colour, name). Labels show only the m/z value.
pub fn draw_spectrum(
    ui: &mut egui::Ui,
    overlays: &[(&MsScan, egui::Color32, String)],
    mz_view: &mut Option<(f64, f64)>,
    band: &mut Option<(f32, f32)>,
) {
    let c = theme::colors();
    let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
    let rect = response.rect;
    painter.rect_filled(rect, 4.0, c.paper);
    let font = egui::FontId::proportional(12.0);

    let usable: Vec<(&MsScan, egui::Color32, &String)> = overlays
        .iter()
        .filter(|(s, _, _)| !s.mz.is_empty())
        .map(|(s, col, n)| (*s, *col, n))
        .collect();
    if usable.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No mass spectrum to show. Open an Agilent .D run, then tick a run.",
            font,
            c.text,
        );
        return;
    }

    let plot = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 56.0, rect.top() + 10.0),
        egui::pos2(rect.right() - 16.0, rect.bottom() - 34.0),
    );
    let mut mz_min = f64::INFINITY;
    let mut mz_max = f64::NEG_INFINITY;
    for (s, _, _) in &usable {
        for m in &s.mz {
            mz_min = mz_min.min(*m);
            mz_max = mz_max.max(*m);
        }
    }
    let full_lo = (mz_min.floor() - 2.0).max(0.0);
    let full_hi = (mz_max.ceil() + 2.0).max(full_lo + 10.0);
    let full = (full_lo, full_hi);
    // Zooming out may go well past the data (up to 4x the data, at least 1000 m/z).
    let outer = (0.0, (full_hi * 4.0).max(1000.0));
    let (mut lo, mut hi) = mz_view.unwrap_or(full);

    if response.hovered() {
        let factor = wheel_factor(ui);
        if factor != 1.0 {
            if let Some(pos) = response.hover_pos() {
                let frac = ((pos.x - plot.left()) / plot.width()).clamp(0.0, 1.0) as f64;
                (lo, hi) = zoom_range(lo, hi, outer, 1.0, frac, factor);
            }
        }
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        let dx = response.drag_delta().x as f64;
        let shift = -dx / plot.width() as f64 * (hi - lo);
        (lo, hi) = pan_range(lo, hi, outer, shift);
    }
    if response.drag_started_by(egui::PointerButton::Secondary) {
        if let Some(press) = ui.input(|i| i.pointer.press_origin()) {
            *band = Some((press.x, press.x));
        }
    }
    if response.dragged_by(egui::PointerButton::Secondary) {
        if let (Some(b), Some(pos)) = (band.as_mut(), response.interact_pointer_pos()) {
            b.1 = pos.x;
        }
    }
    if response.drag_stopped_by(egui::PointerButton::Secondary) {
        if let Some((a, b)) = band.take() {
            let x0 = a.min(b).max(plot.left());
            let x1 = a.max(b).min(plot.right());
            if x1 - x0 > 4.0 {
                let current = hi - lo;
                let t0 = lo + ((x0 - plot.left()) / plot.width()) as f64 * current;
                let t1 = lo + ((x1 - plot.left()) / plot.width()) as f64 * current;
                lo = t0.max(full_lo);
                hi = t1.min(full_hi);
            }
        }
    }
    if response.double_clicked() {
        lo = full_lo;
        hi = full_hi;
    }
    *mz_view = view_or_none(lo, hi, full);

    let bases: Vec<f64> = usable
        .iter()
        .map(|(s, _, _)| s.intensity.iter().cloned().fold(1e-9_f64, f64::max))
        .collect();

    // Y-axis: the tallest visible ion, plus headroom so the top peak never touches the border.
    let mut vis_max = 1.0_f64;
    for (k, (s, _, _)) in usable.iter().enumerate() {
        for (mz, inten) in s.mz.iter().zip(s.intensity.iter()) {
            if *mz >= lo && *mz <= hi {
                vis_max = vis_max.max(inten / bases[k] * 100.0);
            }
        }
    }
    let y_top = vis_max * 1.35;
    let span = (hi - lo).max(1e-9);
    let x_of = |mz: f64| plot.left() + ((mz - lo) / span) as f32 * plot.width();
    let y_of = |pct: f64| plot.bottom() - (pct / y_top) as f32 * plot.height();

    let axis = egui::Stroke::new(1.0_f32, c.axis);
    painter.line_segment([plot.left_bottom(), plot.right_bottom()], axis);
    painter.line_segment([plot.left_top(), plot.left_bottom()], axis);
    let step = nice_step(span);
    let decimals = axis_label_decimals(step);
    let mut tick = (lo / step).ceil() * step;
    while tick <= hi {
        let x = x_of(tick);
        painter.line_segment(
            [egui::pos2(x, plot.bottom()), egui::pos2(x, plot.bottom() + 4.0)],
            axis,
        );
        painter.text(
            egui::pos2(x, plot.bottom() + 6.0),
            egui::Align2::CENTER_TOP,
            format!("{tick:.decimals$}"),
            font.clone(),
            c.text,
        );
        tick += step;
    }
    for k in 0..=4 {
        let pct = vis_max * k as f64 / 4.0;
        painter.text(
            egui::pos2(plot.left() - 6.0, y_of(pct)),
            egui::Align2::RIGHT_CENTER,
            format!("{pct:.0}"),
            font.clone(),
            c.text,
        );
    }
    painter.text(
        egui::pos2(plot.center().x, rect.bottom() - 4.0),
        egui::Align2::CENTER_BOTTOM,
        "m/z (scroll to zoom, right-drag to zoom to band, drag to pan)",
        egui::FontId::proportional(11.0),
        c.text,
    );

    for (k, (s, col, _)) in usable.iter().enumerate() {
        for (mz, inten) in s.mz.iter().zip(s.intensity.iter()) {
            if *mz < lo || *mz > hi {
                continue;
            }
            let pct = inten / bases[k] * 100.0;
            let x = x_of(*mz);
            let width = if pct >= 99.9 { 2.0_f32 } else { 1.5_f32 };
            painter.line_segment(
                [egui::pos2(x, plot.bottom()), egui::pos2(x, y_of(pct))],
                egui::Stroke::new(width, *col),
            );
        }
    }

    // Labels: the strongest visible ions of the first spectrum, as m/z values only.
    let (first, first_col, _) = usable[0];
    let mut ranked: Vec<(f64, f64)> = first
        .mz
        .iter()
        .zip(first.intensity.iter())
        .filter(|(mz, _)| **mz >= lo && **mz <= hi)
        .map(|(mz, v)| (*mz, v / bases[0] * 100.0))
        .collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
    for (mz, pct) in ranked.iter().take(6) {
        painter.text(
            egui::pos2(x_of(*mz), (y_of(*pct) - 2.0).max(plot.top() + 12.0)),
            egui::Align2::CENTER_BOTTOM,
            format!("{:.*}", mz_decimals(), mz),
            egui::FontId::proportional(11.0),
            first_col,
        );
    }

    // Names of the spectra shown, top right, in their colours.
    let names: Vec<(String, egui::Color32)> = usable
        .iter()
        .map(|(_, col, n)| ((*n).clone(), *col))
        .collect();
    draw_top_right_names(&painter, rect, &names, 6.0);

    if let Some((a, b)) = *band {
        let r = egui::Rect::from_min_max(
            egui::pos2(a.min(b), plot.top()),
            egui::pos2(a.max(b), plot.bottom()),
        );
        painter.rect_filled(r, 0.0, c.band);
    }

    if response.hovered() && !response.dragged() {
        if let Some(pos) = response.hover_pos() {
            if plot.contains(pos) {
                let mz = lo + ((pos.x - plot.left()) / plot.width()) as f64 * span;
                painter.line_segment(
                    [egui::pos2(pos.x, plot.top()), egui::pos2(pos.x, plot.bottom())],
                    egui::Stroke::new(1.0_f32, c.axis),
                );
                painter.text(
                    egui::pos2(pos.x + 4.0, plot.top() + 2.0),
                    egui::Align2::LEFT_TOP,
                    format!("m/z {:.*}", mz_decimals(), mz),
                    egui::FontId::proportional(11.0),
                    c.text,
                );
            }
        }
    }
}

// ---- ion abundance table -----------------------------------------------------------------

/// Ion abundance for each spectrum shown, laid out like the peak integration table: one
/// table per spectrum, with the m/z, its abundance and its abundance relative to the base peak.
pub fn spectrum_tables(ui: &mut egui::Ui, overlays: &[(&MsScan, egui::Color32, String)]) {
    let usable: Vec<&(&MsScan, egui::Color32, String)> =
        overlays.iter().filter(|(s, _, _)| !s.mz.is_empty()).collect();
    if usable.is_empty() {
        ui.label("No spectrum to list. Open an Agilent .D run, then tick a run.");
        return;
    }
    egui::ScrollArea::both().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            for (k, (scan, _, name)) in usable.iter().enumerate() {
                ui.vertical(|ui| {
                    ui.strong(name.as_str());
                    let base = scan.intensity.iter().cloned().fold(1e-9_f64, f64::max);
                    let mut rows: Vec<(f64, f64)> = scan
                        .mz
                        .iter()
                        .cloned()
                        .zip(scan.intensity.iter().cloned())
                        .collect();
                    rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
                    egui::Grid::new(("ion_grid", k))
                        .striped(true)
                        .spacing([16.0, 4.0])
                        .show(ui, |ui| {
                            for h in ["m/z", "Abundance", "Abundance %"] {
                                ui.strong(h);
                            }
                            ui.end_row();
                            for (mz, v) in rows {
                                ui.label(format!("{:.*}", mz_decimals(), mz));
                                ui.label(format!("{v:.0}"));
                                ui.label(format!("{:.2}", v / base * 100.0));
                                ui.end_row();
                            }
                        });
                });
                ui.add_space(24.0);
            }
        });
    });
}

// ---- peak table --------------------------------------------------------------------------

/// The peak table. Click a number to select a peak; right-click a number to delete it.
pub fn peak_table(
    ui: &mut egui::Ui,
    peaks: &[Peak],
    run: &Run,
    selected: Option<usize>,
) -> PeakAction {
    if peaks.is_empty() {
        ui.label("No peaks found. Try a lower minimum peak height, or integrate one by hand.");
        return PeakAction::None;
    }
    let mut action = PeakAction::None;
    let mut total_area = 0.0;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("peak_grid")
            .striped(true)
            .spacing([16.0, 4.0])
            .show(ui, |ui| {
                for h in [
                    "Peak",
                    "Apex RT (min)",
                    "Start (min)",
                    "End (min)",
                    "Height",
                    "Area (counts·min)",
                    "Area %",
                ] {
                    ui.strong(h);
                }
                ui.end_row();

                for (i, p) in peaks.iter().enumerate() {
                    let number = ui.selectable_label(selected == Some(i), format!("{}", i + 1));
                    if number.clicked() {
                        action = PeakAction::Select(i);
                    }
                    number.context_menu(|ui| {
                        if ui.button("Delete peak").clicked() {
                            action = PeakAction::Delete(i);
                            ui.close_menu();
                        }
                    });
                    ui.label(format!("{:.3}", run.points[p.apex].rt));
                    ui.label(format!("{:.3}", run.points[p.start].rt));
                    ui.label(format!("{:.3}", run.points[p.end].rt));
                    ui.label(format!("{:.0}", p.height));
                    ui.label(format!("{:.1}", p.area));
                    ui.label(format!("{:.2}", p.pct));
                    ui.end_row();
                    total_area += p.area;
                }

                ui.strong("Total");
                ui.label("");
                ui.label("");
                ui.label("");
                ui.label("");
                ui.strong(format!("{:.1}", total_area));
                ui.strong("100.00");
                ui.end_row();
            });
    });
    action
}

/// The strongest ions of a scan as text, e.g. "128.1 (100%), 127.1 (13%)".
pub fn top_ions_text(scan: &MsScan) -> String {
    let base = scan.intensity.iter().cloned().fold(1e-9_f64, f64::max);
    let mut ranked: Vec<(f64, f64)> = scan
        .mz
        .iter()
        .cloned()
        .zip(scan.intensity.iter().cloned())
        .collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));
    ranked
        .iter()
        .take(6)
        .map(|(mz, v)| format!("{:.*} ({:.0}%)", mz_decimals(), mz, v / base * 100.0))
        .collect::<Vec<_>>()
        .join(", ")
}
