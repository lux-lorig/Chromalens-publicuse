mod agilent;
mod converter;
mod critters;
mod data;
mod export;
mod icon;
mod mzml;
mod predictor;
mod theme;
mod views;

use data::{build_peaks, demo_run, file_label, parse_run, scan_folder, Peak, Run};
use eframe::egui;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use views::{
    draw_chromatogram, draw_spectrum, peak_table, spectrum_tables, top_ions_text, ChromaEvents,
    PeakAction,
};

/// The app's name, shown in the window title and the toolbar.
const APP_TITLE: &str = "Chromalens GC-MS";
/// Peak finding smooths over this many points on each side.
const HALF_WINDOW: usize = 1;
/// Peaks lower than this share of the tallest peak are not picked automatically.
const MIN_PEAK_PCT: f64 = 1.0;
/// How many commands Ctrl+Z can step back through.
const UNDO_LIMIT: usize = 100;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--write-icon") {
        write_icon(&args, pos);
        return Ok(());
    }
    // `--check-mzml <file.mzML> [retention time]` reads an mzML file and prints a summary.
    if let Some(pos) = args.iter().position(|a| a == "--check-mzml") {
        let file = args.get(pos + 1).map(PathBuf::from).unwrap_or_default();
        let rt: f64 = args.get(pos + 2).and_then(|s| s.parse().ok()).unwrap_or(8.0);
        match mzml::load_mzml(&file) {
            Ok(scans) => {
                println!("spectra: {}", scans.len());
                let nearest = scans
                    .iter()
                    .min_by(|a, b| {
                        (a.rt_min - rt)
                            .abs()
                            .partial_cmp(&(b.rt_min - rt).abs())
                            .unwrap_or(Ordering::Equal)
                    });
                if let Some(s) = nearest {
                    println!(
                        "nearest to {rt}: scan {} rt {:.4} ms level {} tic {:.0} points {}",
                        s.id, s.rt_min, s.ms_level, s.tic, s.mz.len()
                    );
                    println!("strongest ions: {}", top_ions_text(s));
                }
            }
            Err(e) => println!("error: {e}"),
        }
        return Ok(());
    }
    if let Some(pos) = args.iter().position(|a| a == "--write-ico") {
        write_ico(&args, pos);
        return Ok(());
    }
    if let Some(pos) = args.iter().position(|a| a == "--check-d") {
        check_run(&args, pos);
        return Ok(());
    }
    // `--export-d <run.D> <out.xlsx> <scan,scan,...>` writes spectra without opening the window.
    if let Some(pos) = args.iter().position(|a| a == "--export-d") {
        export_run(&args, pos);
        return Ok(());
    }
    // `--figure-d <run.D> <out.xlsx> <retention time>` writes the figure for a clicked time.
    if let Some(pos) = args.iter().position(|a| a == "--figure-d") {
        figure_run(&args, pos);
        return Ok(());
    }

    let screenshot = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    // Optional, repeatable: `--open <run.D or file>` opens that run at startup.
    let open: Vec<PathBuf> = args
        .iter()
        .enumerate()
        .filter(|(_, a)| a.as_str() == "--open")
        .filter_map(|(i, _)| args.get(i + 1).map(PathBuf::from))
        .collect();
    // Optional: `--tick-all` ticks every opened run (handy for screenshots).
    let tick_all = args.iter().any(|a| a == "--tick-all");
    // Calm (Phoebe palette) is the default look. `--hyperpop` starts in the hyperpop look instead.
    let start_hyperpop = args.iter().any(|a| a == "--hyperpop");
    // Optional: `--nyan` sends the nyan cat across the screen at startup (for screenshots).
    let start_nyan = args.iter().any(|a| a == "--nyan");
    // Optional: `--duck` shows Mister Duck straight away (handy for screenshots).
    let start_duck = args.iter().any(|a| a == "--duck");

    let icon_size = 256;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_inner_size([1360.0, 820.0])
            .with_icon(egui::IconData {
                rgba: icon::rgba(icon_size),
                width: icon_size,
                height: icon_size,
            }),
        ..Default::default()
    };

    eframe::run_native(
        APP_TITLE,
        options,
        Box::new(move |_cc| {
            Ok(Box::new(CraftApp::new(Startup {
                screenshot: screenshot.clone(),
                open: open.clone(),
                tick_all,
                hyperpop: start_hyperpop,
                nyan: start_nyan,
                duck: start_duck,
            })))
        }),
    )
}

/// `--write-icon <file.png> [size]`: writes the logo as a PNG (512 x 512 by default) and exits.
fn write_icon(args: &[String], pos: usize) {
    let out = args
        .get(pos + 1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("icon.png"));
    let size: u32 = args.get(pos + 2).and_then(|s| s.parse().ok()).unwrap_or(512);
    match image::RgbaImage::from_raw(size, size, icon::rgba(size)) {
        Some(buf) => match buf.save(&out) {
            Ok(_) => println!("wrote icon to {}", out.display()),
            Err(e) => println!("could not write icon: {e}"),
        },
        None => println!("icon had an unexpected size"),
    }
}

/// `--write-ico <file.ico>`: writes the logo as a Windows icon (256 x 256, PNG inside).
fn write_ico(args: &[String], pos: usize) {
    let out = args
        .get(pos + 1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("icon.ico"));
    let size = 256;
    let Some(img) = image::RgbaImage::from_raw(size, size, icon::rgba(size)) else {
        println!("icon had an unexpected size");
        return;
    };
    let mut png: Vec<u8> = Vec::new();
    if let Err(e) = img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png) {
        println!("could not encode icon: {e}");
        return;
    }
    // ICO header, one entry (width and height 0 mean 256), then the PNG bytes.
    let mut ico: Vec<u8> = vec![0, 0, 1, 0, 1, 0];
    ico.extend_from_slice(&[0, 0, 0, 0]);
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&png);
    match std::fs::write(&out, ico) {
        Ok(()) => println!("wrote icon to {}", out.display()),
        Err(e) => println!("could not write icon: {e}"),
    }
}

/// Command-line check: `--check-d <run.D> [retention time]` prints the scan nearest that
/// time and its strongest ions, without opening the window.
fn check_run(args: &[String], pos: usize) {
    let dir = args.get(pos + 1).map(PathBuf::from).unwrap_or_default();
    let rt: f64 = args
        .get(pos + 2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(8.786);
    match agilent::load_d_folder(&dir) {
        Ok(scans) => {
            println!("scans: {}", scans.len());
            let nearest = scans
                .iter()
                .enumerate()
                .min_by(|a, b| {
                    (a.1.rt_min - rt)
                        .abs()
                        .partial_cmp(&(b.1.rt_min - rt).abs())
                        .unwrap_or(Ordering::Equal)
                })
                .map(|(i, _)| i);
            if let Some(i) = nearest {
                let s = &scans[i];
                println!(
                    "nearest to {rt}: scan {} rt {:.4} tic {:.0} base m/z {:.2} base {:.0} points {}",
                    s.id,
                    s.rt_min,
                    s.tic,
                    s.base_mz,
                    s.base_intensity,
                    s.mz.len()
                );
                println!("strongest ions: {}", top_ions_text(s));
            }
        }
        Err(e) => println!("error: {e}"),
    }
}

/// Command-line export: `--export-d <run.D> <out.xlsx> <scan,scan,...>`.
fn export_run(args: &[String], pos: usize) {
    let dir = args.get(pos + 1).map(PathBuf::from).unwrap_or_default();
    let out = args
        .get(pos + 2)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("spectra.xlsx"));
    let indices: Vec<usize> = args
        .get(pos + 3)
        .map(|s| s.split(',').filter_map(|n| n.trim().parse().ok()).collect())
        .unwrap_or_default();
    match agilent::load_d_folder(&dir) {
        Ok(scans) => {
            let picked: Vec<(&agilent::MsScan, String)> = indices
                .iter()
                .filter_map(|&i| {
                    scans
                        .get(i)
                        .map(|s| (s, format!("RT {:.3} min (scan {})", s.rt_min, s.id)))
                })
                .collect();
            match export::export_spectra(&out, &picked) {
                Ok(()) => println!("exported {} spectra to {}", picked.len(), out.display()),
                Err(e) => println!("export failed: {e}"),
            }
        }
        Err(e) => println!("error: {e}"),
    }
}

/// Command-line figure: `--figure-d <run.D> <out.xlsx> <retention time>` writes the same
/// figure the export button writes, for the scan nearest that time.
fn figure_run(args: &[String], pos: usize) {
    let dir = args.get(pos + 1).map(PathBuf::from).unwrap_or_default();
    let out = args
        .get(pos + 2)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("figure.xlsx"));
    // Several spots: give comma-separated retention times, e.g. 8.786,9.4
    let times: Vec<f64> = args
        .get(pos + 3)
        .map(|s| s.split(',').filter_map(|n| n.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![8.786]);
    match agilent::load_d_folder(&dir) {
        Ok(scans) => {
            let run = Run::from_scans(file_label(&dir), scans);
            let chromatogram: Vec<(f64, f64)> = run.points.iter().map(|p| (p.rt, p.y)).collect();
            let indices: Vec<usize> = times
                .iter()
                .map(|&t| data::nearest_index(&run.points, t))
                .collect();
            let spots: Vec<export::Spot> = indices
                .iter()
                .enumerate()
                .map(|(k, &idx)| export::Spot {
                    label: format!("M{}", k + 1),
                    rt: run.points[idx].rt,
                    scan: &run.scans[idx],
                })
                .collect();
            match export::export_figure(&out, &run.name, &chromatogram, &spots) {
                Ok(()) => println!("exported figure to {}", out.display()),
                Err(e) => println!("export failed: {e}"),
            }
        }
        Err(e) => println!("error: {e}"),
    }
}

/// Options from the command line.
struct Startup {
    screenshot: Option<PathBuf>,
    open: Vec<PathBuf>,
    tick_all: bool,
    hyperpop: bool,
    nyan: bool,
    duck: bool,
}

/// The panes that can be hidden and shown again.
#[derive(Clone, Copy)]
enum Pane {
    Navigator,
    Predictor,
    Peaks,
    MsPeaks,
    Spectrum,
}

/// Which panes are shown. Each one is hidden with its Hide button or the View menu.
#[derive(Clone, Copy)]
struct Panes {
    navigator: bool,
    predictor: bool,
    peaks: bool,
    ms_peaks: bool,
    spectrum: bool,
}

impl Default for Panes {
    fn default() -> Self {
        Self {
            navigator: true,
            predictor: true,
            peaks: true,
            ms_peaks: true,
            spectrum: true,
        }
    }
}

impl Panes {
    fn set(&mut self, pane: Pane, shown: bool) {
        match pane {
            Pane::Navigator => self.navigator = shown,
            Pane::Predictor => self.predictor = shown,
            Pane::Peaks => self.peaks = shown,
            Pane::MsPeaks => self.ms_peaks = shown,
            Pane::Spectrum => self.spectrum = shown,
        }
    }
}

/// A pane heading with a small Hide button on the right. Returns true when Hide was pressed.
fn pane_heading(ui: &mut egui::Ui, title: &str) -> bool {
    let mut hide = false;
    ui.horizontal(|ui| {
        ui.heading(title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Hide").clicked() {
                hide = true;
            }
        });
    });
    hide
}

/// One file finished in a batch conversion.
struct BatchEvent {
    index: usize,
    total: usize,
    name: String,
    result: Result<PathBuf, String>,
}

/// The two modes: GC-MS (2 decimals) and mass spec / Orbitrap (4 decimals, formula predictor).
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    GcMs,
    Orbitrap,
}

impl Mode {
    /// Decimals m/z values are shown with in this mode.
    fn decimals(self) -> usize {
        match self {
            Mode::GcMs => 2,
            Mode::Orbitrap => 4,
        }
    }

    fn saved_name(self) -> &'static str {
        match self {
            Mode::GcMs => "gcms",
            Mode::Orbitrap => "orbitrap",
        }
    }

    fn from_saved(text: &str) -> Mode {
        if text.trim() == "orbitrap" {
            Mode::Orbitrap
        } else {
            Mode::GcMs
        }
    }
}

/// One opened run, with its own peaks and its own cursor (the time point it shows).
struct LoadedRun {
    path: Option<PathBuf>,
    run: Run,
    peaks: Vec<Peak>,
    selected: Option<usize>,
    /// The time point (scan index) the cursor sits on.
    cursor: Option<usize>,
    /// The scan whose mass spectrum this run contributes to the spectrum pane.
    shown: Option<usize>,
    /// A ticked run is shown: its chromatogram trace and its spectrum.
    ticked: bool,
    /// Peaks the person integrated by hand, as (start, end) point indices.
    manual: Vec<(usize, usize)>,
    /// Automatic peaks the person deleted, by apex index.
    removed: Vec<usize>,
    /// Marked spots (scan indices), in the order they were marked.
    marks: Vec<usize>,
}

/// The parts of one run that Ctrl+Z puts back.
#[derive(Clone)]
struct RunState {
    ticked: bool,
    shown: Option<usize>,
    marks: Vec<usize>,
    manual: Vec<(usize, usize)>,
    removed: Vec<usize>,
    selected: Option<usize>,
    cursor: Option<usize>,
}

/// Everything Ctrl+Z restores: the state of every open run and which run is active.
#[derive(Clone)]
struct Snapshot {
    runs: Vec<RunState>,
    active: Option<usize>,
}

/// The ticked runs, in the order they were opened. These are the runs on screen.
fn ticked_runs(loaded: &[LoadedRun]) -> Vec<usize> {
    (0..loaded.len()).filter(|&i| loaded[i].ticked).collect()
}

/// The spectra the mass spectrum pane shows: the shown spectrum of every ticked run.
fn overlay_list(loaded: &[LoadedRun]) -> Vec<(&agilent::MsScan, egui::Color32, String)> {
    let palette = theme::colors().palette;
    let mut out = Vec::new();
    for (k, &i) in ticked_runs(loaded).iter().enumerate() {
        let l = &loaded[i];
        if let Some(scan) = l.shown.and_then(|c| l.run.scans.get(c)) {
            out.push((
                scan,
                palette[k % palette.len()],
                format!("{} · RT {:.3} min", l.run.name, scan.rt_min),
            ));
        }
    }
    out
}

/// The predicted isotope pattern as sticks: m/z across, relative abundance up.
fn draw_isotope_pattern(ui: &mut egui::Ui, peaks: &[predictor::Peak]) {
    let (response, painter) =
        ui.allocate_painter(egui::vec2(ui.available_width(), 150.0), egui::Sense::hover());
    let rect = response.rect;
    painter.rect_filled(rect, 4.0, theme::colors().paper);
    if peaks.is_empty() {
        return;
    }
    let lo = peaks.iter().map(|p| p.mz).fold(f64::INFINITY, f64::min) - 1.0;
    let hi = peaks.iter().map(|p| p.mz).fold(f64::NEG_INFINITY, f64::max) + 1.0;
    let plot = rect.shrink2(egui::vec2(10.0, 14.0));
    let x_of = |mz: f64| plot.left() + ((mz - lo) / (hi - lo).max(1e-9)) as f32 * plot.width();
    let colours = theme::colors();
    for p in peaks {
        let x = x_of(p.mz);
        let top = plot.bottom() - (p.pct / 100.0) as f32 * plot.height();
        painter.line_segment(
            [egui::pos2(x, plot.bottom()), egui::pos2(x, top)],
            egui::Stroke::new(2.0_f32, colours.peak),
        );
        if p.pct >= 5.0 {
            painter.text(
                egui::pos2(x, top - 2.0),
                egui::Align2::CENTER_BOTTOM,
                format!("{:.2}", p.mz),
                egui::FontId::proportional(10.0),
                colours.text,
            );
        }
    }
    painter.line_segment(
        [egui::pos2(plot.left(), plot.bottom()), egui::pos2(plot.right(), plot.bottom())],
        egui::Stroke::new(1.0_f32, colours.axis),
    );
}

fn save_png(img: &egui::ColorImage, path: &Path) {
    let [w, h] = img.size;
    let bytes: Vec<u8> = img.as_raw().to_vec();
    match image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
        Some(buf) => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match buf.save(path) {
                Ok(_) => println!("saved screenshot to {}", path.display()),
                Err(e) => eprintln!("could not save screenshot: {e}"),
            }
        }
        None => eprintln!("screenshot had an unexpected size"),
    }
}

/// A cat face for the hyperpop look: a round head, two ears, eyes, a nose and whiskers.
fn draw_cat(painter: &egui::Painter, c: egui::Pos2, r: f32) {
    use egui::{pos2, Color32, Stroke};
    let fill = Color32::from_rgb(255, 222, 240);
    let line = Color32::from_rgb(130, 60, 255);
    let ear_l = vec![
        pos2(c.x - r * 0.95, c.y - r * 0.15),
        pos2(c.x - r * 0.85, c.y - r * 1.15),
        pos2(c.x - r * 0.10, c.y - r * 0.75),
    ];
    let ear_r = vec![
        pos2(c.x + r * 0.95, c.y - r * 0.15),
        pos2(c.x + r * 0.85, c.y - r * 1.15),
        pos2(c.x + r * 0.10, c.y - r * 0.75),
    ];
    painter.add(egui::Shape::convex_polygon(ear_l, fill, Stroke::new(1.5_f32, line)));
    painter.add(egui::Shape::convex_polygon(ear_r, fill, Stroke::new(1.5_f32, line)));
    painter.circle(c, r, fill, Stroke::new(1.5_f32, line));
    for sx in [-0.38_f32, 0.38] {
        painter.circle_filled(pos2(c.x + r * sx, c.y - r * 0.1), r * 0.10, line);
    }
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(c.x - r * 0.12, c.y + r * 0.12),
            pos2(c.x + r * 0.12, c.y + r * 0.12),
            pos2(c.x, c.y + r * 0.26),
        ],
        Color32::from_rgb(255, 90, 170),
        Stroke::NONE,
    ));
    for sx in [-1.0_f32, 1.0] {
        for dy in [0.18_f32, 0.34] {
            painter.line_segment(
                [
                    pos2(c.x + sx * r * 0.55, c.y + r * dy),
                    pos2(c.x + sx * r * 1.30, c.y + r * (dy - 0.08)),
                ],
                Stroke::new(1.0_f32, line),
            );
        }
    }
}

/// Rainbow stripes along the top and bottom edges of the window (hyperpop look only).
fn draw_rainbows(painter: &egui::Painter, screen: egui::Rect) {
    let colours = [
        egui::Color32::from_rgb(255, 80, 160),
        egui::Color32::from_rgb(255, 160, 60),
        egui::Color32::from_rgb(255, 240, 90),
        egui::Color32::from_rgb(110, 240, 130),
        egui::Color32::from_rgb(70, 200, 255),
        egui::Color32::from_rgb(160, 110, 255),
    ];
    let band = screen.width() / colours.len() as f32;
    for (k, col) in colours.iter().enumerate() {
        let x0 = screen.left() + band * k as f32;
        let top = egui::Rect::from_min_max(
            egui::pos2(x0, screen.top()),
            egui::pos2(x0 + band, screen.top() + 5.0),
        );
        let bottom = egui::Rect::from_min_max(
            egui::pos2(x0, screen.bottom() - 5.0),
            egui::pos2(x0 + band, screen.bottom()),
        );
        painter.rect_filled(top, 0.0, *col);
        painter.rect_filled(bottom, 0.0, *col);
    }
}

/// A nyan cat that flies across the screen for a moment (hyperpop look only). It is drawn
/// procedurally: a rainbow trail, a pop-tart body, a cat head and wiggling legs.
struct Nyan {
    start: f64,
    duration: f64,
    left_to_right: bool,
    height: f32,
}

fn draw_nyan(painter: &egui::Painter, screen: egui::Rect, nyan: &Nyan, now: f64) {
    use egui::{pos2, vec2, Color32, Stroke};
    let t = ((now - nyan.start) / nyan.duration).clamp(0.0, 1.0) as f32;
    let dir: f32 = if nyan.left_to_right { 1.0 } else { -1.0 };
    let travel = screen.width() + 260.0;
    let cx = if nyan.left_to_right {
        screen.left() - 130.0 + travel * t
    } else {
        screen.right() + 130.0 - travel * t
    };
    let cy = screen.top() + screen.height() * nyan.height + (t * 26.0).sin() * 10.0;

    // Wavy rainbow trail behind the cat.
    let rainbow = [
        Color32::from_rgb(255, 80, 160),
        Color32::from_rgb(255, 160, 60),
        Color32::from_rgb(255, 240, 90),
        Color32::from_rgb(110, 240, 130),
        Color32::from_rgb(70, 200, 255),
        Color32::from_rgb(160, 110, 255),
    ];
    for (k, col) in rainbow.iter().enumerate() {
        let y0 = cy - 16.0 + k as f32 * 5.0;
        let pts: Vec<egui::Pos2> = (0..=12)
            .map(|s| {
                let u = s as f32 / 12.0;
                let x = cx - dir * (36.0 + 150.0 * u);
                let y = y0 + (u * 9.0 + t * 30.0 + k as f32).sin() * 3.0;
                pos2(x, y)
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new(4.0_f32, *col)));
    }

    // Pop-tart body with pink frosting and sprinkles.
    let body = egui::Rect::from_center_size(pos2(cx, cy), vec2(70.0, 44.0));
    painter.rect_filled(body, 10.0, Color32::from_rgb(255, 214, 110));
    painter.rect_filled(body.shrink(6.0), 6.0, Color32::from_rgb(255, 130, 200));
    for (sx, sy) in [(-14.0_f32, -6.0_f32), (4.0, -10.0), (12.0, 4.0), (-6.0, 6.0), (-18.0, 8.0)] {
        painter.circle_filled(pos2(cx + sx, cy + sy), 2.0, Color32::WHITE);
    }

    // Wiggling legs under the body.
    for k in 0..4 {
        let lx = cx - dir * 24.0 + dir * k as f32 * 14.0;
        let wiggle = (t * 40.0 + k as f32).sin() * 4.0;
        painter.line_segment(
            [pos2(lx, cy + 20.0), pos2(lx + wiggle, cy + 32.0)],
            Stroke::new(2.5_f32, Color32::from_rgb(150, 110, 170)),
        );
    }

    // Cat head at the front.
    draw_cat(painter, pos2(cx + dir * 42.0, cy - 2.0), 17.0);
}

/// A burst of coloured sparkles (hyperpop look only). It lasts about a second.
struct Burst {
    center: egui::Pos2,
    start: f64,
    particles: Vec<(egui::Vec2, egui::Color32, f32)>,
}

fn draw_burst(painter: &egui::Painter, burst: &Burst, now: f64) {
    use egui::{pos2, Color32, Stroke};
    let t = ((now - burst.start) / 1.0).clamp(0.0, 1.0) as f32;
    let alpha = (255.0 * (1.0 - t)) as u8;
    for (vel, col, size) in &burst.particles {
        let p = burst.center + *vel * t + egui::vec2(0.0, 260.0 * t * t);
        let [r, g, b, _] = col.to_array();
        let c = Color32::from_rgba_unmultiplied(r, g, b, alpha);
        let s = size * (1.0 - 0.5 * t);
        painter.circle_filled(p, s, c);
        painter.line_segment([pos2(p.x - s * 2.2, p.y), pos2(p.x + s * 2.2, p.y)], Stroke::new(1.0_f32, c));
        painter.line_segment([pos2(p.x, p.y - s * 2.2), pos2(p.x, p.y + s * 2.2)], Stroke::new(1.0_f32, c));
    }
}

/// The first-run tutorial: a title and a short description for each step.
const TUTORIAL: [(&str, &str); 6] = [
    (
        "1. Load your data",
        "Drop a data folder or a .D run onto the window, or press 'Choose data folder'. Click a run's name to select it.",
    ),
    (
        "2. Show a run",
        "Tick the checkbox beside a run. Its chromatogram and mass spectrum appear. Only ticks change what is shown.",
    ),
    (
        "3. Pick a time point",
        "Click the chromatogram. The orange line is the time point. Click a peak number in the table to jump to that peak.",
    ),
    (
        "4. Mark spots",
        "Press M, or press 'Mark spot (M)', to mark the time point. Each marked spot appears as M1, M2 ... on the chromatogram.",
    ),
    (
        "5. Integrate and edit peaks",
        "Press 'Integrate a peak', then drag across a peak. Right-click a peak number to delete it. Ctrl+Z (Cmd+Z on Mac) undoes the last change.",
    ),
    (
        "6. Export",
        "'Export figure to Excel' writes the chromatogram with every marked spot and each spot's mass spectrum. 'Export marked spots' writes the abundance tables as CSV and Excel.",
    ),
];

struct CraftApp {
    loaded: Vec<LoadedRun>,
    /// The nyan cat currently flying across the screen, if any.
    nyan: Option<Nyan>,
    /// Sparkle bursts currently on screen (hyperpop look only).
    bursts: Vec<Burst>,
    /// Dolphins, the sage duck and the flying critters (hyperpop look only).
    critters: critters::Critters,
    /// The tutorial window, and the step it shows.
    tutorial_open: bool,
    tutorial_step: usize,
    /// Random numbers for the nyan cat (a small xorshift generator).
    rng: u64,
    /// The run the name highlight is on. Clicking a name only moves this.
    active: Option<usize>,
    folders: Vec<PathBuf>,
    /// Runs found in the chosen folders that are not opened yet.
    available: Vec<PathBuf>,
    /// Visible retention-time range of the chromatogram.
    view: Option<(f64, f64)>,
    /// Visible m/z range of the mass spectrum.
    mz_view: Option<(f64, f64)>,
    zoom_band: Option<(f32, f32)>,
    spectrum_band: Option<(f32, f32)>,
    /// Set by the Integrate button: the next drag on the chromatogram becomes a peak.
    integrate_armed: bool,
    /// The background msconvert job, while a .raw file is being converted.
    conversion: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    /// The background search for msconvert, while it is running.
    locate: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
    /// Save each converted mzML in the same folder as its RAW file (instead of the save folder).
    save_next_to_raw: bool,
    /// A batch conversion of every RAW file in the chosen folders, while it is running.
    batch: Option<std::sync::mpsc::Receiver<BatchEvent>>,
    batch_ok: usize,
    batch_failed: usize,
    batch_last_error: String,
    /// Set by the Stop menu item; the batch thread checks it before each file.
    batch_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Set by the batch thread when it has sent its last event (finished or stopped).
    batch_finished: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Which panes are shown.
    panes: Panes,
    /// GC-MS or mass spec / Orbitrap.
    mode: Mode,
    /// The formula predictor's inputs and its last result (recomputed when an input changes).
    formula: String,
    positive: bool,
    counterion: usize,
    prediction_key: Option<(String, bool, usize)>,
    prediction: Option<Result<predictor::Prediction, String>>,
    peak_band: Option<(f32, f32)>,
    undo_stack: Vec<Snapshot>,
    /// True for the bubblegum hyperpop look, false for the calm purple look.
    hyperpop: bool,
    status: String,
    screenshot: Option<PathBuf>,
    frame: u32,
    shot_requested: bool,
}

impl CraftApp {
    fn new(startup: Startup) -> Self {
        let demo_mode = startup.screenshot.is_some() && startup.open.is_empty();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;
        let mut app = Self {
            loaded: Vec::new(),
            nyan: None,
            bursts: Vec::new(),
            critters: critters::Critters::new(seed).with_duck_now(startup.duck),
            // The tutorial opens only the first time; closing it is remembered.
            tutorial_open: startup.screenshot.is_none()
                && converter::saved_text("tutorial-seen.txt").is_none(),
            locate: None,
            batch: None,
            save_next_to_raw: converter::save_next_to_raw(),
            batch_ok: 0,
            batch_failed: 0,
            batch_last_error: String::new(),
            batch_stop: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            batch_finished: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            panes: Panes::default(),
            mode: Mode::from_saved(&converter::saved_text("mode.txt").unwrap_or_default()),
            formula: "C10H8".into(),
            positive: true,
            counterion: 0,
            prediction_key: None,
            prediction: None,
            tutorial_step: 0,
            rng: seed,
            active: None,
            folders: Vec::new(),
            available: Vec::new(),
            view: None,
            mz_view: None,
            zoom_band: None,
            spectrum_band: None,
            integrate_armed: false,
            conversion: None,
            peak_band: None,
            undo_stack: Vec::new(),
            hyperpop: startup.hyperpop,
            status: String::new(),
            screenshot: startup.screenshot,
            frame: 0,
            shot_requested: false,
        };
        views::set_mz_decimals(app.mode.decimals());
        if demo_mode {
            app.use_demo();
        }
        for path in startup.open {
            app.open_path(path);
        }
        if startup.tick_all {
            for i in 0..app.loaded.len() {
                app.set_ticked(i, true);
            }
        }
        if startup.nyan {
            // Already half way across, so a screenshot taken a moment after start shows it.
            app.nyan = Some(Nyan {
                start: -1.5,
                duration: 6.0,
                left_to_right: true,
                height: 0.4,
            });
        }
        // Look for msconvert in the background the first time, so it is ready when needed.
        if app.screenshot.is_none() && converter::find_msconvert().is_none() {
            app.start_search();
        }
        app
    }

    /// Converts every RAW file in the chosen folders to mzML, one after another, in the
    /// background. A file that already has an up-to-date mzML is not converted again.
    fn start_batch_export(&mut self, raws: Vec<PathBuf>) {
        if self.batch.is_some() {
            self.status = "A batch conversion is already running. Please wait.".into();
            return;
        }
        if raws.is_empty() {
            self.status = "No .raw files were found.".into();
            return;
        }
        if converter::find_thermo_parser().is_none() && converter::find_msconvert().is_none() {
            self.start_search();
            self.status = "Converting RAW files needs ThermoRawFileParser or msconvert. Searching for msconvert now.".into();
            return;
        }
        let out_dir = converter::output_folder();
        let next_to_raw = converter::save_next_to_raw();
        if !next_to_raw {
            if let Err(e) = converter::check_writable(&out_dir) {
                self.status = e;
                return;
            }
        }
        let total = raws.len();
        let (tx, rx) = std::sync::mpsc::channel();
        let folder_for_status = out_dir.clone();
        self.batch_stop.store(false, std::sync::atomic::Ordering::SeqCst);
        self.batch_finished.store(false, std::sync::atomic::Ordering::SeqCst);
        let stop = self.batch_stop.clone();
        let finished = self.batch_finished.clone();
        std::thread::spawn(move || {
            for (index, raw) in raws.into_iter().enumerate() {
                if stop.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let name = file_label(&raw);
                let dir = if next_to_raw {
                    raw.parent().map(PathBuf::from).unwrap_or_else(|| out_dir.clone())
                } else {
                    out_dir.clone()
                };
                let result = match converter::up_to_date_mzml(&raw, &dir) {
                    Some(mzml) => Ok(mzml),
                    None => converter::convert_raw(&raw, &dir),
                };
                if tx.send(BatchEvent { index, total, name, result }).is_err() {
                    break;
                }
            }
            finished.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        self.batch = Some(rx);
        self.batch_ok = 0;
        self.batch_failed = 0;
        self.batch_last_error.clear();
        self.status = if next_to_raw {
            format!("Converting {total} RAW file(s) to mzML, saving each next to its RAW file.")
        } else {
            format!(
                "Converting {total} RAW file(s) to mzML. Saving to {}",
                folder_for_status.display()
            )
        };
    }

    /// Searches for msconvert in a background thread. The result is saved for next time.
    fn start_search(&mut self) {
        if self.locate.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(converter::search_for_msconvert());
        });
        self.locate = Some(rx);
        self.status = "Searching this computer for ProteoWizard msconvert…".into();
    }

    fn make_loaded(&self, path: Option<PathBuf>, run: Run) -> LoadedRun {
        let peaks = build_peaks(&run.points, HALF_WINDOW, MIN_PEAK_PCT, &[], &[]);
        LoadedRun {
            path,
            run,
            peaks,
            selected: None,
            cursor: None,
            shown: None,
            ticked: false,
            manual: Vec::new(),
            removed: Vec::new(),
            marks: Vec::new(),
        }
    }

    fn use_demo(&mut self) {
        let l = self.make_loaded(None, demo_run());
        self.loaded.push(l);
        let i = self.loaded.len() - 1;
        self.set_ticked(i, true);
        self.active = Some(i);
        self.status = "Showing demo data (synthetic, not a real sample).".into();
    }

    /// The run the chromatogram's clicks, peaks and cursor belong to: the active run if it is
    /// shown, otherwise the first shown run. `None` when nothing is shown.
    fn focus(&self) -> Option<usize> {
        match self.active {
            Some(a) if self.loaded.get(a).map_or(false, |l| l.ticked) => Some(a),
            _ => ticked_runs(&self.loaded).first().copied(),
        }
    }

    /// Makes a run the active one (no view change) and sets its default first peak.
    fn activate(&mut self, i: usize) {
        if i >= self.loaded.len() {
            return;
        }
        self.active = Some(i);
        let l = &mut self.loaded[i];
        if l.cursor.is_none() && !l.peaks.is_empty() {
            l.selected = Some(0);
            l.cursor = Some(l.peaks[0].apex);
        }
    }

    /// Ticks or unticks a run. Ticking shows the run (chromatogram and spectrum) at its
    /// cursor. This is what changes the view.
    fn set_ticked(&mut self, i: usize, on: bool) {
        let l = &mut self.loaded[i];
        l.ticked = on;
        l.shown = if on { l.cursor } else { None };
        if on {
            self.view = None;
            self.mz_view = None;
            self.zoom_band = None;
            self.spectrum_band = None;
            self.activate(i);
        }
    }

    // ---- Ctrl+Z history ------------------------------------------------------------------

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            runs: self
                .loaded
                .iter()
                .map(|l| RunState {
                    ticked: l.ticked,
                    shown: l.shown,
                    manual: l.manual.clone(),
                    removed: l.removed.clone(),
                    marks: l.marks.clone(),
                    selected: l.selected,
                    cursor: l.cursor,
                })
                .collect(),
            active: self.active,
        }
    }

    /// Converts a Thermo .raw file to mzML in the background with msconvert, then opens it.
    /// An mzML written earlier for this file is reused when it is up to date.
    fn start_conversion(&mut self, raw: PathBuf) {
        if self.conversion.is_some() {
            self.status = "A conversion is already running. Please wait for it to finish.".into();
            return;
        }
        let out_dir = converter::output_folder_for(&raw);
        if let Err(e) = converter::check_writable(&out_dir) {
            self.status = e;
            return;
        }
        if let Some(mzml) = converter::up_to_date_mzml(&raw, &out_dir) {
            self.status = format!("Using the mzML already made for {}.", file_label(&raw));
            self.open_path(mzml);
            return;
        }
        if converter::find_thermo_parser().is_none() && converter::find_msconvert().is_none() {
            self.start_search();
            self.status = "Converting a Thermo .raw file needs ThermoRawFileParser or ProteoWizard msconvert. Searching for msconvert now. When it is found, open the .raw file again.".into();
            return;
        }
        let name = file_label(&raw);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = converter::convert_raw(&raw, &out_dir);
            let _ = tx.send(result);
        });
        self.conversion = Some(rx);
        self.status = format!(
            "Converting {name} to mzML with msconvert. This can take a few minutes. Saving to {}",
            converter::output_folder().display()
        );
    }

    /// Remember the state before a command changes it, so Ctrl+Z can go back.
    fn push_undo(&mut self) {
        self.undo_stack.push(self.snapshot());
        if self.undo_stack.len() > UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
    }

    fn undo(&mut self) {
        let Some(snap) = self.undo_stack.pop() else {
            self.status = "Nothing to undo.".into();
            return;
        };
        if self.loaded.len() > snap.runs.len() {
            self.loaded.truncate(snap.runs.len());
        }
        for (l, st) in self.loaded.iter_mut().zip(snap.runs.iter()) {
            l.ticked = st.ticked;
            l.shown = st.shown;
            l.manual = st.manual.clone();
            l.removed = st.removed.clone();
            l.marks = st.marks.clone();
            l.selected = st.selected;
            l.cursor = st.cursor;
        }
        self.active = snap.active.filter(|&a| a < self.loaded.len());
        self.recompute_all();
        self.status = "Undone.".into();
    }

    // ---- runs and folders ----------------------------------------------------------------

    /// Loads a run into the navigator (not shown yet), or highlights it if already loaded.
    fn open_path(&mut self, path: PathBuf) {
        if let Some(i) = self.loaded.iter().position(|l| l.path.as_ref() == Some(&path)) {
            self.active = Some(i);
            return;
        }
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if extension == "raw" {
            self.start_conversion(path);
            return;
        }
        let result = if agilent::is_d_folder(&path) {
            agilent::load_d_folder(&path)
                .map(|scans| Run::from_scans(file_label(&path), scans))
        } else if extension == "mzml" {
            mzml::load_mzml(&path).map(|scans| Run::from_scans(file_label(&path), scans))
        } else {
            parse_run(&path)
        };
        match result {
            Ok(run) => {
                self.push_undo();
                self.status = format!("Loaded {}. Tick it to show it.", run.name);
                let l = self.make_loaded(Some(path), run);
                self.loaded.push(l);
                self.activate(self.loaded.len() - 1);
            }
            Err(e) => self.status = e,
        }
    }

    /// Remembers a folder and lists the runs in it. Runs already loaded stay as they are.
    fn add_folder(&mut self, folder: PathBuf) {
        if !self.folders.contains(&folder) {
            self.folders.push(folder);
        }
        self.refresh_folders();
    }

    /// Looks again in every remembered folder, so new runs appear in the list.
    fn refresh_folders(&mut self) {
        self.available = self
            .folders
            .iter()
            .flat_map(|f| scan_folder(f))
            .collect();
        self.status = format!("{} run(s) found in the chosen folders.", self.available.len());
    }

    /// Rebuilds one run's peak list from its automatic, deleted and hand-drawn peaks.
    fn rebuild_peaks(&mut self, i: usize) {
        let l = &mut self.loaded[i];
        l.peaks = build_peaks(&l.run.points, HALF_WINDOW, MIN_PEAK_PCT, &l.removed, &l.manual);
        if let Some(s) = l.selected {
            if s >= l.peaks.len() {
                l.selected = None;
            }
        }
    }

    fn recompute_all(&mut self) {
        for i in 0..self.loaded.len() {
            self.rebuild_peaks(i);
        }
    }

    // ---- peaks and cursor ----------------------------------------------------------------

    fn select_peak(&mut self, i: usize) {
        if let Some(a) = self.focus() {
            let l = &mut self.loaded[a];
            if let Some(p) = l.peaks.get(i) {
                l.selected = Some(i);
                l.cursor = Some(p.apex);
                if l.ticked {
                    l.shown = Some(p.apex);
                }
            }
        }
    }

    /// Moves the cursor to a time point. For a shown run, its spectrum follows the cursor.
    fn select_scan(&mut self, idx: usize) {
        if let Some(a) = self.focus() {
            let l = &mut self.loaded[a];
            l.cursor = Some(idx);
            l.selected = l.peaks.iter().position(|p| idx >= p.start && idx <= p.end);
            if l.ticked {
                l.shown = Some(idx);
            }
        }
    }

    /// Removes a peak from the focused run's list. Hand-drawn peaks are forgotten; automatic
    /// ones stay removed while the peak settings are unchanged.
    fn delete_peak(&mut self, i: usize) {
        let Some(a) = self.focus() else {
            return;
        };
        let Some(p) = self.loaded[a].peaks.get(i) else {
            return;
        };
        let (start, end, apex) = (p.start, p.end, p.apex);
        self.push_undo();
        {
            let l = &mut self.loaded[a];
            if let Some(pos) = l.manual.iter().position(|&(s, e)| s == start && e == end) {
                l.manual.remove(pos);
            } else {
                l.removed.push(apex);
            }
            l.selected = None;
        }
        self.rebuild_peaks(a);
        self.status = format!("Deleted peak {}. Ctrl+Z puts it back.", i + 1);
    }

    /// Adds a peak the person drew on the chromatogram, and selects it.
    fn add_manual(&mut self, start: usize, end: usize) {
        let Some(a) = self.focus() else {
            return;
        };
        self.push_undo();
        self.loaded[a].manual.push((start, end));
        self.rebuild_peaks(a);
        let l = &mut self.loaded[a];
        if let Some(i) = l.peaks.iter().position(|p| p.start == start && p.end == end) {
            l.selected = Some(i);
            l.cursor = Some(l.peaks[i].apex);
            let rt = l.run.points[l.peaks[i].apex].rt;
            self.status = format!("Integrated a peak at {rt:.3} min.");
        }
    }

    /// Exports one figure: the chromatogram with every marked spot, and the mass spectrum of
    /// each marked spot underneath. With no marks, the clicked position is exported.
    fn export_figure_action(&mut self) {
        let Some(a) = self.focus() else {
            self.status = "Tick a run and click the chromatogram first.".into();
            return;
        };
        let l = &self.loaded[a];
        let mut spot_points: Vec<usize> = l.marks.clone();
        if spot_points.is_empty() {
            match l.cursor {
                Some(c) => spot_points.push(c),
                None => {
                    self.status = "Click the chromatogram to choose a position first.".into();
                    return;
                }
            }
        }
        let spots: Vec<export::Spot> = spot_points
            .iter()
            .enumerate()
            .filter_map(|(k, &idx)| {
                l.run.scans.get(idx).map(|scan| export::Spot {
                    label: format!("M{}", k + 1),
                    rt: l.run.points[idx].rt,
                    scan,
                })
            })
            .collect();
        if spots.is_empty() {
            self.status = "This run has no mass spectrum at those positions.".into();
            return;
        }
        let chromatogram: Vec<(f64, f64)> = l.run.points.iter().map(|p| (p.rt, p.y)).collect();
        let name = l.run.name.clone();
        let count = spots.len();

        let Some(path) = rfd::FileDialog::new()
            .set_title("Export figure to Excel")
            .set_file_name("figure.xlsx")
            .add_filter("Excel workbook", &["xlsx"])
            .save_file()
        else {
            return;
        };
        let path = path.with_extension("xlsx");
        self.status = match export::export_figure(&path, &name, &chromatogram, &spots) {
            Ok(()) => format!("Exported figure with {count} spot(s) to {}", path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    /// Marks the cursor's time point as a spot (trigger: the Mark button or the M key).
    fn mark_spot(&mut self) {
        let Some(a) = self.focus() else {
            self.status = "Tick a run and click the chromatogram first.".into();
            return;
        };
        let Some(cursor) = self.loaded[a].cursor else {
            self.status = "Click the chromatogram to choose a spot first.".into();
            return;
        };
        if self.loaded[a].marks.contains(&cursor) {
            self.status = "That spot is already marked.".into();
            return;
        }
        self.push_undo();
        self.loaded[a].marks.push(cursor);
        let number = self.loaded[a].marks.len();
        let rt = self.loaded[a].run.points[cursor].rt;
        self.status = format!("Marked spot M{number} at {rt:.3} min.");
    }

    /// Exports the mass spectrum of every marked spot: a CSV file and an Arial 12 Excel file.
    fn export_marked_spots(&mut self) {
        let Some(a) = self.focus() else {
            self.status = "Tick a run and mark some spots first.".into();
            return;
        };
        let l = &self.loaded[a];
        if l.marks.is_empty() {
            self.status = "No spots marked yet. Click the chromatogram, then press M.".into();
            return;
        }
        let spots: Vec<export::Spot> = l
            .marks
            .iter()
            .enumerate()
            .filter_map(|(k, &idx)| {
                l.run.scans.get(idx).map(|scan| export::Spot {
                    label: format!("Spot M{}", k + 1),
                    rt: l.run.points[idx].rt,
                    scan,
                })
            })
            .collect();
        if spots.is_empty() {
            self.status = "The marked spots have no mass spectrum.".into();
            return;
        }
        let count = spots.len();
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export marked spots")
            .set_file_name("marked_spots.csv")
            .add_filter("CSV", &["csv"])
            .save_file()
        else {
            return;
        };
        let csv_path = path.with_extension("csv");
        let xlsx_path = path.with_extension("xlsx");
        let csv = export::export_spots_csv(&csv_path, &spots);
        let xlsx = export::export_spots_xlsx(&xlsx_path, &spots);
        self.status = match (csv, xlsx) {
            (Ok(()), Ok(())) => format!(
                "Exported {count} spot(s) to {} and {}",
                csv_path.display(),
                xlsx_path.display()
            ),
            (Err(e), _) => format!("CSV export failed: {e}"),
            (_, Err(e)) => format!("Excel export failed: {e}"),
        };
    }

    /// Starts a burst of sparkles at a point.
    fn spawn_burst(&mut self, center: egui::Pos2, now: f64) {
        let rainbow = [
            egui::Color32::from_rgb(255, 80, 160),
            egui::Color32::from_rgb(255, 160, 60),
            egui::Color32::from_rgb(255, 240, 90),
            egui::Color32::from_rgb(110, 240, 130),
            egui::Color32::from_rgb(70, 200, 255),
            egui::Color32::from_rgb(160, 110, 255),
        ];
        let mut particles = Vec::new();
        for _ in 0..34 {
            let angle = (self.rand01() * std::f64::consts::TAU) as f32;
            let speed = 150.0 + 300.0 * self.rand01() as f32;
            let vel = egui::vec2(angle.cos(), angle.sin()) * speed;
            let col = rainbow[(self.rand01() * rainbow.len() as f64) as usize % rainbow.len()];
            let size = 3.0 + 4.0 * self.rand01() as f32;
            particles.push((vel, col, size));
        }
        self.bursts.push(Burst {
            center,
            start: now,
            particles,
        });
        if self.bursts.len() > 12 {
            self.bursts.remove(0);
        }
    }

    /// Bursts where the pointer is, and often somewhere else on screen (hyperpop only).
    fn maybe_explosion(&mut self, now: f64, pointer: egui::Pos2, screen: egui::Rect) {
        if !self.hyperpop {
            return;
        }
        if self.rand01() < 0.3 {
            self.spawn_burst(pointer, now);
        }
        if self.rand01() < 0.1 {
            let x = screen.left() + screen.width() * self.rand01() as f32;
            let y = screen.top() + screen.height() * self.rand01() as f32;
            self.spawn_burst(egui::pos2(x, y), now);
        }
    }

    /// A random number between 0 and 1.
    fn rand01(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng % 1_000_000) as f64 / 1_000_000.0
    }

    /// Sometimes (about one action in three) sends the nyan cat across the screen.
    fn maybe_nyan(&mut self, now: f64) {
        if !self.hyperpop || self.nyan.is_some() {
            return;
        }
        if self.rand01() < 0.12 {
            let left_to_right = self.rand01() < 0.5;
            let height = 0.12 + 0.7 * self.rand01() as f32;
            let duration = 3.0 + 1.5 * self.rand01();
            self.nyan = Some(Nyan {
                start: now,
                duration,
                left_to_right,
                height,
            });
        }
    }

    /// The hyperpop extras: a bubble cursor, rainbows and cats. Drawn on top, never clickable.
    fn draw_hyperpop_extras(&self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("hyperpop_extras"),
        ));
        draw_rainbows(&painter, screen);
        for (fx, fy) in [(0.985_f32, 0.975_f32), (0.012, 0.975), (0.985, 0.04)] {
            let c = egui::pos2(screen.left() + screen.width() * fx, screen.top() + screen.height() * fy);
            let r = if fx > 0.5 && fy < 0.5 { 14.0 } else { 16.0 };
            draw_cat(&painter, c, r);
        }
        if let Some(pos) = ctx.pointer_hover_pos() {
            ctx.set_cursor_icon(egui::CursorIcon::None);
            let bubble = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 110);
            painter.circle(
                pos,
                11.0,
                bubble,
                egui::Stroke::new(2.0_f32, egui::Color32::from_rgba_unmultiplied(255, 110, 210, 230)),
            );
            painter.circle_filled(
                egui::pos2(pos.x - 4.0, pos.y - 4.0),
                3.0,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 230),
            );
        }
    }
}

impl eframe::App for CraftApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        theme::set_hyperpop(self.hyperpop);
        ctx.set_visuals(theme::visuals());

        if let Some(out) = self.screenshot.clone() {
            let shot = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            match shot {
                Some(img) => {
                    save_png(&img, &out);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                None => {
                    self.frame += 1;
                    if self.frame == 120 && !self.shot_requested {
                        self.shot_requested = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                    }
                    ctx.request_repaint();
                }
            }
        }

        // Drag and drop: a folder is scanned for runs, a run folder or file is loaded.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            if path.is_dir() && !agilent::is_d_folder(&path) {
                self.add_folder(path);
            } else {
                self.open_path(path);
            }
        }
        let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());

        // Keyboard: Ctrl+Z (Cmd+Z on Mac) undoes the last command; Esc cancels integrating.
        let want_undo = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z));
        let want_mark = ctx.input(|i| i.key_pressed(egui::Key::M) && !i.modifiers.command);
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.integrate_armed = false;
        }

        let mut want_folder = false;
        let mut want_file = false;
        let mut want_export = false;
        let mut want_clear = false;
        let mut want_refresh = false;
        let mut want_spots = false;
        let mut want_mark_click = false;
        let mut want_find_msconvert = false;
        let mut want_find_thermo = false;
        let mut want_save_folder = false;
        let mut want_batch = false;
        let mut want_convert_folder = false;
        let mut want_stop_batch = false;
        // A pane whose Hide button was pressed this frame.
        let mut hide: Option<Pane> = None;
        let mut pick_file: Option<PathBuf> = None;
        let mut pick_active: Option<usize> = None;
        let mut pick_peak: Option<usize> = None;
        let mut toggle: Option<usize> = None;
        let mut table_action = PeakAction::None;
        let mut chroma_events = ChromaEvents::default();

        // The batch conversion: report each file as it finishes.
        if self.batch.is_some() {
            // Read the flag before the events: once it is set, every event has been sent.
            let thread_finished = self.batch_finished.load(std::sync::atomic::Ordering::SeqCst);
            let events: Vec<BatchEvent> = self
                .batch
                .as_ref()
                .map(|rx| rx.try_iter().collect())
                .unwrap_or_default();
            for ev in events {
                match &ev.result {
                    Ok(_) => self.batch_ok += 1,
                    Err(e) => {
                        self.batch_failed += 1;
                        self.batch_last_error = e.clone();
                    }
                }
                let done = ev.index + 1 == ev.total;
                if done {
                    self.batch = None;
                    self.status = format!(
                        "Finished: {} converted, {} failed. {}",
                        self.batch_ok,
                        self.batch_failed,
                        if self.batch_last_error.is_empty() {
                            String::new()
                        } else {
                            format!("Last problem: {}", self.batch_last_error)
                        }
                    );
                } else {
                    self.status = format!(
                        "Converting {} ({}/{}). {} done, {} failed.",
                        ev.name,
                        ev.index + 1,
                        ev.total,
                        self.batch_ok,
                        self.batch_failed
                    );
                }
            }
            // The thread stopped early (Stop was pressed): finish without a last event.
            if thread_finished && self.batch.is_some() {
                self.batch = None;
                self.status = format!(
                    "Stopped. {} converted, {} failed. {}",
                    self.batch_ok,
                    self.batch_failed,
                    if self.batch_last_error.is_empty() {
                        String::new()
                    } else {
                        format!("Last problem: {}", self.batch_last_error)
                    }
                );
            }
            if self.batch.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }

        // The background search for msconvert: when it ends, save what it found, or ask.
        let located = self.locate.as_ref().map(|rx| rx.try_recv());
        match located {
            None => {}
            Some(Ok(Some(path))) => {
                self.locate = None;
                self.status = match converter::save_msconvert(&path) {
                    Ok(()) => format!("Found msconvert at {}", path.display()),
                    Err(e) => e,
                };
            }
            Some(Ok(None)) => {
                self.locate = None;
                self.status = "msconvert was not found automatically. Choose msconvert.exe.".into();
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Find ProteoWizard msconvert")
                    .pick_file()
                {
                    self.status = match converter::save_msconvert(&path) {
                        Ok(()) => format!("msconvert saved: {}", path.display()),
                        Err(e) => e,
                    };
                }
            }
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.locate = None;
            }
        }

        // A running msconvert job: when it finishes, open the mzML it wrote.
        let polled = self.conversion.as_ref().map(|rx| rx.try_recv());
        match polled {
            None => {}
            Some(Ok(Ok(mzml))) => {
                self.conversion = None;
                self.open_path(mzml);
            }
            Some(Ok(Err(e))) => {
                self.conversion = None;
                self.status = e;
            }
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.conversion = None;
                self.status = "The conversion stopped unexpectedly.".into();
            }
        }

        // Arrow keys step through the focused run's peaks.
        let down = ctx.input(|i| i.key_pressed(egui::Key::ArrowDown));
        let up = ctx.input(|i| i.key_pressed(egui::Key::ArrowUp));
        if down || up {
            if let Some(a) = self.focus() {
                let l = &self.loaded[a];
                let n = l.peaks.len();
                if n > 0 {
                    pick_peak = Some(match l.selected {
                        Some(i) if down => (i + 1).min(n - 1),
                        Some(i) => i.saturating_sub(1),
                        None => 0,
                    });
                }
            }
        }

        // The menu bar: every option sits in a drop-down menu.
        let has_focus = self.focus().is_some();
        let has_cursor = self.focus().is_some_and(|a| self.loaded[a].cursor.is_some());
        let has_marks = self.focus().is_some_and(|a| !self.loaded[a].marks.is_empty());
        egui::TopBottomPanel::top("menubar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.strong(APP_TITLE);
                ui.menu_button("File", |ui| {
                    if ui.button("Choose data folder…").clicked() {
                        want_folder = true;
                        ui.close_menu();
                    }
                    if ui.button("Open one file…").clicked() {
                        want_file = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Refresh folders").clicked() {
                        want_refresh = true;
                        ui.close_menu();
                    }
                    if ui.button("Clear all ticks").clicked() {
                        want_clear = true;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Mode", |ui| {
                    let before = self.mode;
                    ui.selectable_value(&mut self.mode, Mode::GcMs, "GC-MS");
                    ui.selectable_value(&mut self.mode, Mode::Orbitrap, "Mass spec / Orbitrap");
                    if self.mode != before {
                        views::set_mz_decimals(self.mode.decimals());
                        let _ = converter::save_text("mode.txt", self.mode.saved_name());
                    }
                });
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut self.panes.navigator, "Data navigator");
                    if self.mode == Mode::Orbitrap {
                        ui.checkbox(&mut self.panes.predictor, "Formula predictor");
                    }
                    ui.checkbox(&mut self.panes.peaks, "Peak integration table");
                    ui.checkbox(&mut self.panes.ms_peaks, "MS peaks table");
                    ui.checkbox(&mut self.panes.spectrum, "MS spectrum panel");
                    ui.separator();
                    if ui.button("Show all panes").clicked() {
                        self.panes = Panes::default();
                        ui.close_menu();
                    }
                });
                ui.menu_button("Look", |ui| {
                    ui.selectable_value(&mut self.hyperpop, true, "Hyperpop");
                    ui.selectable_value(&mut self.hyperpop, false, "Calm");
                });
                ui.menu_button("Tools", |ui| {
                    if ui
                        .add_enabled(has_cursor, egui::Button::new("Mark spot (M)"))
                        .clicked()
                    {
                        want_mark_click = true;
                        ui.close_menu();
                    }
                    let label = if self.integrate_armed {
                        "Cancel integrating (Esc)"
                    } else {
                        "Integrate a peak"
                    };
                    if ui.add_enabled(has_focus, egui::Button::new(label)).clicked() {
                        self.integrate_armed = !self.integrate_armed;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Find msconvert…").clicked() {
                        want_find_msconvert = true;
                        ui.close_menu();
                    }
                    if ui.button("Find ThermoRawFileParser…").clicked() {
                        want_find_thermo = true;
                        ui.close_menu();
                    }
                    if ui.button("Save folder…").clicked() {
                        want_save_folder = true;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Export", |ui| {
                    if ui
                        .add_enabled(has_focus, egui::Button::new("Export figure to Excel…"))
                        .clicked()
                    {
                        want_export = true;
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(has_marks, egui::Button::new("Export marked spots…"))
                        .clicked()
                    {
                        want_spots = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .checkbox(&mut self.save_next_to_raw, "Save mzML next to the RAW file")
                        .changed()
                    {
                        let _ = converter::set_save_next_to_raw(self.save_next_to_raw);
                    }
                    if ui.button("Convert all RAW files in chosen folders to mzML").clicked() {
                        want_batch = true;
                        ui.close_menu();
                    }
                    if ui.button("Convert a whole folder to mzML…").clicked() {
                        want_convert_folder = true;
                        ui.close_menu();
                    }
                    let converting = self.batch.is_some();
                    if ui
                        .add_enabled(converting, egui::Button::new("Stop the conversion"))
                        .clicked()
                    {
                        want_stop_batch = true;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("Tutorial").clicked() {
                        self.tutorial_open = true;
                        self.tutorial_step = 0;
                        ui.close_menu();
                    }
                });
            });
            if !self.status.is_empty() {
                ui.label(self.status.as_str());
            }
        });

        egui::SidePanel::left("navigator")
            .default_width(280.0)
            .resizable(true)
            .show_animated(ctx, self.panes.navigator, |ui| {
                if pane_heading(ui, "Data navigator") {
                    hide = Some(Pane::Navigator);
                }
                ui.label("Drop a data folder or a .D run onto this window, or use 'Choose data folder'.");
                ui.horizontal(|ui| {
                    if ui.small_button("Refresh folders").clicked() {
                        want_refresh = true;
                    }
                    if ui.small_button("Clear all ticks").clicked() {
                        want_clear = true;
                    }
                });
                ui.label("Click a name to select it. Tick it to show it.");
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("runs")
                    .show(ui, |ui| {
                        if self.loaded.is_empty() && self.available.is_empty() {
                            ui.label("No runs yet.");
                        }
                        for (i, l) in self.loaded.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let mut on = l.ticked;
                                if ui.checkbox(&mut on, "").changed() {
                                    toggle = Some(i);
                                }
                                if ui
                                    .selectable_label(self.active == Some(i), l.run.name.as_str())
                                    .clicked()
                                {
                                    pick_active = Some(i);
                                }
                            });
                        }
                        let unopened: Vec<&PathBuf> = self
                            .available
                            .iter()
                            .filter(|p| !self.loaded.iter().any(|l| l.path.as_ref() == Some(*p)))
                            .collect();
                        if !unopened.is_empty() {
                            ui.separator();
                            ui.label("In the chosen folders:");
                            for p in unopened {
                                if ui.selectable_label(false, file_label(p)).clicked() {
                                    pick_file = Some(p.clone());
                                }
                            }
                        }
                    });
            });

        // Orbitrap mode only: the formula predictor (ion m/z and isotope pattern).
        if self.mode == Mode::Orbitrap && self.panes.predictor {
            let key = (self.formula.clone(), self.positive, self.counterion);
            if self.prediction_key.as_ref() != Some(&key) {
                let counterion = predictor::Counterion::ALL[self.counterion];
                self.prediction = Some(predictor::predict(&self.formula, self.positive, counterion));
                self.prediction_key = Some(key);
            }
            egui::SidePanel::right("predictor")
                .default_width(360.0)
                .resizable(true)
                .show(ctx, |ui| {
                    if pane_heading(ui, "Formula predictor") {
                        hide = Some(Pane::Predictor);
                    }
                    ui.horizontal(|ui| {
                        ui.label("Formula:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.formula)
                                .desired_width(200.0)
                                .hint_text("e.g. C10H8"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.positive, true, "Positive ion");
                        ui.selectable_value(&mut self.positive, false, "Negative ion");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Counterion:");
                        for (k, c) in predictor::Counterion::ALL.iter().enumerate() {
                            ui.selectable_value(&mut self.counterion, k, c.label());
                        }
                    });
                    ui.separator();
                    match &self.prediction {
                        Some(Ok(p)) => {
                            ui.label(format!("Formula: {}", p.formula));
                            ui.label(format!("Neutral monoisotopic mass: {:.4} Da", p.neutral_mass));
                            ui.strong(format!("Predicted {}: m/z {:.4}", p.ion_label, p.ion_mz));
                            ui.add_space(6.0);
                            draw_isotope_pattern(ui, &p.peaks);
                            ui.add_space(6.0);
                            egui::ScrollArea::vertical().id_salt("isotopes").show(ui, |ui| {
                                egui::Grid::new("isotope_grid")
                                    .striped(true)
                                    .spacing([16.0, 4.0])
                                    .show(ui, |ui| {
                                        for h in ["m/z", "Relative %"] {
                                            ui.strong(h);
                                        }
                                        ui.end_row();
                                        for peak in &p.peaks {
                                            ui.label(format!("{:.4}", peak.mz));
                                            ui.label(format!("{:.2}", peak.pct));
                                            ui.end_row();
                                        }
                                    });
                            });
                        }
                        Some(Err(e)) => {
                            ui.colored_label(egui::Color32::from_rgb(160, 30, 110), e.as_str());
                        }
                        None => {}
                    }
                });
        }

        // Right side: the peak integration table on top, the ion abundance table below.
        // Each table can be hidden on its own; the side panel closes when both are hidden.
        egui::SidePanel::right("tables")
            .default_width(460.0)
            .resizable(true)
            .show_animated(ctx, self.panes.peaks || self.panes.ms_peaks, |ui| {
                let total = ui.available_height();
                if self.panes.peaks {
                    if pane_heading(ui, "Peak integration") {
                        hide = Some(Pane::Peaks);
                    }
                    let height = if self.panes.ms_peaks { total * 0.42 } else { total * 0.9 };
                    ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
                        match self.focus().and_then(|a| self.loaded.get(a)) {
                            Some(l) => {
                                table_action = peak_table(ui, &l.peaks, &l.run, l.selected);
                            }
                            None => {
                                ui.label("Tick a run to see its peaks.");
                            }
                        }
                    });
                }
                if self.panes.peaks && self.panes.ms_peaks {
                    ui.separator();
                }
                if self.panes.ms_peaks {
                    if pane_heading(ui, "MS peaks (abundance of each mass)") {
                        hide = Some(Pane::MsPeaks);
                    }
                    let overlays = overlay_list(&self.loaded);
                    spectrum_tables(ui, &overlays);
                }
            });

        let overlays = overlay_list(&self.loaded);
        let ticked_count = ticked_runs(&self.loaded).len();
        let can_export = self.focus().is_some();
        let can_spots = self
            .focus()
            .is_some_and(|a| !self.loaded[a].marks.is_empty());

        // Bottom: the mass spectrum of the ticked runs.
        egui::TopBottomPanel::bottom("spectrum")
            .resizable(true)
            .default_height(300.0)
            .min_height(160.0)
            .show_animated(ctx, self.panes.spectrum, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("MS Spectrum Results");
                    ui.separator();
                    if ui
                        .add_enabled(can_export, egui::Button::new("Export figure to Excel…"))
                        .clicked()
                    {
                        want_export = true;
                    }
                    ui.separator();
                    if ui
                        .add_enabled(can_spots, egui::Button::new("Export marked spots…"))
                        .clicked()
                    {
                        want_spots = true;
                    }
                    ui.separator();
                    if ticked_count == 0 {
                        ui.label("Nothing shown.");
                    } else {
                        ui.label(format!("{} shown", ticked_count));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Hide").clicked() {
                            hide = Some(Pane::Spectrum);
                        }
                    });
                });
                draw_spectrum(ui, &overlays, &mut self.mz_view, &mut self.spectrum_band);
            });

        // Apply a Hide button pressed in a side or bottom pane this frame.
        if let Some(pane) = hide {
            self.panes.set(pane, false);
        }

        // Centre: the chromatogram of the ticked runs.
        egui::CentralPanel::default().show(ctx, |ui| match self.focus() {
            Some(a) => {
                let palette = theme::colors().palette;
                let order = ticked_runs(&self.loaded);
                let series: Vec<(&data::Run, egui::Color32)> = order
                    .iter()
                    .enumerate()
                    .map(|(k, &i)| (&self.loaded[i].run, palette[k % palette.len()]))
                    .collect();
                let l = &self.loaded[a];
                chroma_events = draw_chromatogram(
                    ui,
                    &series,
                    &l.run,
                    &l.peaks,
                    l.selected,
                    l.cursor,
                    &l.marks,
                    &mut self.view,
                    &mut self.zoom_band,
                    self.integrate_armed,
                    &mut self.peak_band,
                );
            }
            None => {
                ui.vertical_centered(|ui| {
                    ui.add_space(120.0);
                    ui.heading("Nothing shown yet");
                    ui.label("Tick a run's checkmark to show its chromatogram and mass spectrum.");
                    ui.label("Drop a folder or a .D run here, or open one chromatogram .csv or .tsv.");
                    if ui.button("Choose data folder…").clicked() {
                        want_folder = true;
                    }
                });
            }
        });

        if self.hyperpop {
            self.draw_hyperpop_extras(ctx);
            let now = ctx.input(|i| i.time);
            // The dolphins surf the trace drawn this frame.
            self.critters.trace = std::mem::take(&mut chroma_events.trace);
            self.critters.step(now);
            self.critters.draw(ctx, now);
            if self.critters.is_animating() {
                // Mister Duck and the dolphin only need about 15 frames a second.
                ctx.request_repaint_after(std::time::Duration::from_millis(66));
            }
            self.bursts.retain(|b| now - b.start < 1.0);
            if !self.bursts.is_empty() {
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("bursts"),
                ));
                for b in &self.bursts {
                    draw_burst(&painter, b, now);
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
            if let Some(nyan) = &self.nyan {
                if now - nyan.start > nyan.duration {
                    self.nyan = None;
                } else {
                    let painter = ctx.layer_painter(egui::LayerId::new(
                        egui::Order::Foreground,
                        egui::Id::new("nyan"),
                    ));
                    draw_nyan(&painter, ctx.screen_rect(), nyan, now);
                    ctx.request_repaint_after(std::time::Duration::from_millis(33));
                }
            }
        } else {
            self.nyan = None;
            self.bursts.clear();
        }

        // The first-run tutorial window, shown until it is closed. Closing it is remembered.
        let tutorial_was_open = self.tutorial_open;
        if self.tutorial_open {
            let mut open = self.tutorial_open;
            let mut step = self.tutorial_step;
            let mut done = false;
            egui::Window::new("Quick tutorial")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .default_width(460.0)
                .show(ctx, |ui| {
                    let (title, body) = TUTORIAL[step];
                    ui.heading(title);
                    ui.add_space(4.0);
                    ui.label(body);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(step > 0, egui::Button::new("Back")).clicked() {
                            step -= 1;
                        }
                        ui.label(format!("Step {} of {}", step + 1, TUTORIAL.len()));
                        if step + 1 < TUTORIAL.len() {
                            if ui.button("Next").clicked() {
                                step += 1;
                            }
                        } else if ui.button("Done").clicked() {
                            done = true;
                        }
                    });
                });
            self.tutorial_open = open && !done;
            self.tutorial_step = step;
        }
        if tutorial_was_open && !self.tutorial_open {
            let _ = converter::save_text("tutorial-seen.txt", "1");
        }
        if hovering_files {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_hint"),
            ));
            let screen = ctx.screen_rect();
            painter.rect_filled(
                screen,
                0.0,
                egui::Color32::from_rgba_unmultiplied(255, 120, 200, 70),
            );
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                "Drop a data folder or a .D run to load it",
                egui::FontId::proportional(24.0),
                egui::Color32::from_rgb(90, 30, 90),
            );
        }

        // Any action may send the nyan cat across the hyperpop screen.
        let acted = toggle.is_some()
            || pick_file.is_some()
            || pick_active.is_some()
            || pick_peak.is_some()
            || !matches!(table_action, PeakAction::None)
            || chroma_events.clicked.is_some()
            || chroma_events.drawn.is_some()
            || want_export
            || want_clear
            || want_refresh
            || want_folder
            || want_file
            || want_undo
            || want_mark_click
            || want_mark
            || want_spots;
        let now = ctx.input(|i| i.time);
        if acted {
            self.maybe_nyan(now);
            let screen = ctx.screen_rect();
            let pointer = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(screen.center());
            self.maybe_explosion(now, pointer, screen);
        }

        if want_folder {
            if let Some(folder) = rfd::FileDialog::new()
                .set_title("Choose a folder with GC-MS data")
                .pick_folder()
            {
                self.add_folder(folder);
            }
        }
        if want_file {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("GC-MS data", &["mzML", "csv", "tsv", "txt", "raw"])
                .pick_file()
            {
                self.open_path(path);
            }
        }
        if want_find_msconvert {
            self.start_search();
        }
        if want_find_thermo {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Find ThermoRawFileParser.exe")
                .pick_file()
            {
                self.status = match converter::save_thermo_parser(&path) {
                    Ok(()) => format!("ThermoRawFileParser saved: {}", path.display()),
                    Err(e) => e,
                };
            }
        }
        if want_save_folder {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("Choose where converted mzML files are saved")
                .pick_folder()
            {
                self.status = match converter::check_writable(&dir)
                    .and_then(|_| converter::save_output_folder(&dir))
                {
                    Ok(()) => format!("Converted files will be saved to {}", dir.display()),
                    Err(e) => e,
                };
            }
        }
        if want_batch {
            if self.folders.is_empty() {
                self.status = "Choose a data folder first (File → Choose data folder).".into();
            } else {
                let mut raws: Vec<PathBuf> = self
                    .folders
                    .iter()
                    .flat_map(|f| converter::find_raw_files(f))
                    .collect();
                raws.sort();
                raws.dedup();
                self.start_batch_export(raws);
            }
        }
        if want_convert_folder {
            if let Some(folder) = rfd::FileDialog::new()
                .set_title("Choose a folder with RAW files to convert (subfolders are included)")
                .pick_folder()
            {
                self.status = format!("Looking for RAW files in {} …", folder.display());
                let raws = converter::find_raw_files(&folder);
                self.start_batch_export(raws);
            }
        }
        if want_stop_batch {
            self.batch_stop.store(true, std::sync::atomic::Ordering::SeqCst);
            self.status = "Stopping after the file being converted now…".into();
        }
        if want_refresh {
            self.refresh_folders();
        }

        if want_undo {
            self.undo();
        }
        if want_clear && !ticked_runs(&self.loaded).is_empty() {
            self.push_undo();
            for i in 0..self.loaded.len() {
                self.loaded[i].ticked = false;
                self.loaded[i].shown = None;
            }
        }
        // A checkmark click shows or hides the run.
        if let Some(i) = toggle {
            self.push_undo();
            let on = !self.loaded[i].ticked;
            self.set_ticked(i, on);
        }
        if want_export {
            self.export_figure_action();
        }
        if want_mark_click || want_mark {
            self.mark_spot();
        }
        if want_spots {
            self.export_marked_spots();
        }
        // A name click, or loading a file, only changes which run is selected.
        if let Some(path) = pick_file {
            self.open_path(path);
        } else if let Some(i) = pick_active {
            self.active = Some(i);
        } else if let Some(i) = pick_peak {
            self.select_peak(i);
        }
        match table_action {
            PeakAction::Select(i) => self.select_peak(i),
            PeakAction::Delete(i) => self.delete_peak(i),
            PeakAction::None => {}
        }
        if let Some((s, e)) = chroma_events.drawn {
            self.integrate_armed = false;
            self.add_manual(s, e);
        } else if let Some(idx) = chroma_events.clicked {
            self.select_scan(idx);
        }
    }
}
