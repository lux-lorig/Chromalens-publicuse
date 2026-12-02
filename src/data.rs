//! Data model: chromatogram points, integrated peaks, opened runs, and the readers that
//! turn files into them.

use crate::agilent::MsScan;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug)]
pub struct Point {
    /// Retention time in minutes.
    pub rt: f64,
    /// Intensity (total ion count for .D runs).
    pub y: f64,
}

pub struct Peak {
    pub start: usize,
    pub apex: usize,
    pub end: usize,
    pub height: f64,
    pub area: f64,
    pub pct: f64,
}

/// One opened data file. Points and scans share the same index, so a peak's apex index
/// is also its scan index.
pub struct Run {
    pub name: String,
    pub points: Vec<Point>,
    pub scans: Vec<MsScan>,
}

impl Run {
    pub fn from_scans(name: String, scans: Vec<MsScan>) -> Run {
        let points: Vec<Point> = scans
            .iter()
            .map(|s| Point {
                rt: s.rt_min,
                y: s.tic,
            })
            .collect();
        Run {
            name,
            points,
            scans,
        }
    }
}

pub fn file_label(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn has_data_extension(p: &Path) -> bool {
    matches!(
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("csv" | "tsv" | "txt" | "mzml" | "raw")
    )
}

/// Finds runs inside a chosen folder: .D run folders (also one level down, since
/// exports are often nested) and chromatogram text files.
pub fn scan_folder(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if crate::agilent::is_d_folder(&p) {
                out.push(p);
            } else if let Ok(inner) = std::fs::read_dir(&p) {
                for g in inner.flatten() {
                    let gp = g.path();
                    if gp.is_dir() && crate::agilent::is_d_folder(&gp) {
                        out.push(gp);
                    }
                }
            }
        } else if p.is_file() && has_data_extension(&p) {
            out.push(p);
        }
    }
    out.sort();
    out
}

/// Reads a two-column chromatogram export (retention time in minutes, intensity).
/// Header lines that don't hold two numbers are skipped.
pub fn parse_run(path: &Path) -> Result<Run, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Could not read file: {e}"))?;
    let mut points: Vec<Point> = Vec::new();
    for line in text.lines() {
        let sep = if line.contains('\t') { '\t' } else { ',' };
        let mut parts = line.split(sep);
        let (Some(a), Some(b)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok(rt), Ok(y)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
            points.push(Point { rt, y });
        }
    }
    if points.len() < 3 {
        return Err("No chromatogram points were found in this file.".into());
    }
    Ok(Run {
        name: file_label(path),
        points,
        scans: Vec::new(),
    })
}

/// Synthetic run with full mass spectra, so the screens can be shown without a data file.
pub fn demo_run() -> Run {
    let compounds: Vec<(f64, f64, f64, Vec<(f64, f64)>)> = vec![
        (
            3.9,
            0.04,
            1200.0,
            vec![(41.0, 100.0), (43.0, 80.0), (55.0, 60.0), (69.0, 45.0)],
        ),
        (
            6.2,
            0.05,
            5400.0,
            vec![
                (128.1, 100.0),
                (127.1, 13.0),
                (129.1, 11.0),
                (102.1, 7.0),
                (64.0, 4.0),
                (51.1, 4.0),
                (75.0, 3.0),
                (77.1, 3.0),
            ],
        ),
        (
            7.8,
            0.05,
            2300.0,
            vec![(91.0, 100.0), (65.0, 30.0), (92.0, 15.0)],
        ),
        (
            9.4,
            0.06,
            900.0,
            vec![(57.0, 100.0), (43.0, 70.0), (71.0, 40.0), (85.0, 30.0)],
        ),
        (
            11.1,
            0.07,
            3100.0,
            vec![(104.0, 100.0), (78.0, 35.0), (51.0, 12.0)],
        ),
    ];
    let background = [(18.0, 40.0), (28.0, 60.0), (32.0, 25.0), (44.0, 30.0)];

    let mut scans = Vec::new();
    let mut t = 3.0_f64;
    let mut id = 1;
    while t <= 12.0 {
        let mut mz: Vec<f64> = Vec::new();
        let mut intensity: Vec<f64> = Vec::new();
        for (m, v) in background {
            mz.push(m);
            intensity.push(v);
        }
        for (c, w, h, pattern) in &compounds {
            let d = (t - c) / w;
            let g = h * (-0.5 * d * d).exp();
            if g < 1.0 {
                continue;
            }
            for (m, rel) in pattern {
                mz.push(*m);
                intensity.push(g * rel / 100.0);
            }
        }
        let tic: f64 = intensity.iter().sum();
        let (base_idx, base_intensity) = intensity
            .iter()
            .cloned()
            .enumerate()
            .fold((0usize, 0.0_f64), |acc, (i, v)| if v > acc.1 { (i, v) } else { acc });
        let base_mz = mz[base_idx];
        scans.push(MsScan {
            id,
            rt_min: t,
            ms_level: 1,
            tic,
            base_mz,
            base_intensity,
            mz,
            intensity,
        });
        id += 1;
        t += 0.00517;
    }
    Run::from_scans("Demo run (synthetic, not a real sample)".into(), scans)
}

/// Finds peaks, takes each peak's start and end at the valleys either side,
/// and integrates the area above a straight baseline drawn between those valleys.
pub fn detect_peaks(points: &[Point], half_window: usize, min_pct: f64) -> Vec<Peak> {
    let n = points.len();
    if n < 5 {
        return Vec::new();
    }

    let smooth: Vec<f64> = (0..n)
        .map(|i| {
            let lo = i.saturating_sub(half_window);
            let hi = (i + half_window).min(n - 1);
            let slice = &points[lo..=hi];
            slice.iter().map(|p| p.y).sum::<f64>() / slice.len() as f64
        })
        .collect();

    let max_y = smooth.iter().cloned().fold(0.0_f64, f64::max);
    let min_height = max_y * min_pct / 100.0;

    let mut peaks: Vec<Peak> = Vec::new();
    for i in 1..n - 1 {
        let is_top = smooth[i] > smooth[i - 1] && smooth[i] >= smooth[i + 1];
        if !is_top {
            continue;
        }
        // Walk down each side until the signal stops falling (strictly), so a flat
        // baseline stops at its edge instead of running into the next peak.
        let mut start = i;
        while start > 0 && smooth[start - 1] < smooth[start] {
            start -= 1;
        }
        let mut end = i;
        while end + 1 < n && smooth[end + 1] < smooth[end] {
            end += 1;
        }
        // Height is measured above the higher of the two valleys, not above zero.
        let valley = smooth[start].max(smooth[end]);
        if smooth[i] - valley < min_height {
            continue;
        }
        // Neighbouring peaks may share the valley between them, but not overlap.
        if let Some(prev) = peaks.last() {
            if start < prev.end {
                continue;
            }
        }
        peaks.push(Peak {
            start,
            apex: i,
            end,
            height: 0.0,
            area: 0.0,
            pct: 0.0,
        });
    }

    let mut total = 0.0;
    for p in peaks.iter_mut() {
        let (t0, t1) = (points[p.start].rt, points[p.end].rt);
        let (y0, y1) = (points[p.start].y, points[p.end].y);
        let baseline = |k: usize| -> f64 {
            let f = if t1 > t0 {
                (points[k].rt - t0) / (t1 - t0)
            } else {
                0.0
            };
            y0 + (y1 - y0) * f
        };
        let mut area = 0.0;
        for k in p.start..p.end {
            let a = (points[k].y - baseline(k)).max(0.0);
            let b = (points[k + 1].y - baseline(k + 1)).max(0.0);
            area += 0.5 * (a + b) * (points[k + 1].rt - points[k].rt);
        }
        p.area = area;
        p.height = points[p.apex].y - baseline(p.apex);
        total += area;
    }
    for p in peaks.iter_mut() {
        p.pct = if total > 0.0 {
            p.area / total * 100.0
        } else {
            0.0
        };
    }
    peaks
}

/// Integrates one range the person chose by hand: the apex is the highest point inside it,
/// the baseline is a straight line between the two ends, and the area is above that line.
pub fn integrate_range(points: &[Point], start: usize, end: usize) -> Option<Peak> {
    if end <= start + 1 || end >= points.len() {
        return None;
    }
    let apex = (start..=end).max_by(|&a, &b| {
        points[a]
            .y
            .partial_cmp(&points[b].y)
            .unwrap_or(Ordering::Equal)
    })?;
    let (t0, t1) = (points[start].rt, points[end].rt);
    let (y0, y1) = (points[start].y, points[end].y);
    let baseline = |k: usize| -> f64 {
        let f = if t1 > t0 {
            (points[k].rt - t0) / (t1 - t0)
        } else {
            0.0
        };
        y0 + (y1 - y0) * f
    };
    let mut area = 0.0;
    for k in start..end {
        let a = (points[k].y - baseline(k)).max(0.0);
        let b = (points[k + 1].y - baseline(k + 1)).max(0.0);
        area += 0.5 * (a + b) * (points[k + 1].rt - points[k].rt);
    }
    Some(Peak {
        start,
        apex,
        end,
        height: points[apex].y - baseline(apex),
        area,
        pct: 0.0,
    })
}

/// The peak list for one run: automatic peaks minus the ones the person deleted, plus the
/// peaks they integrated by hand. Percentages are recalculated over the final list.
pub fn build_peaks(
    points: &[Point],
    half_window: usize,
    min_pct: f64,
    removed: &[usize],
    manual: &[(usize, usize)],
) -> Vec<Peak> {
    let mut peaks: Vec<Peak> = detect_peaks(points, half_window, min_pct)
        .into_iter()
        .filter(|p| !removed.contains(&p.apex))
        .collect();
    for &(s, e) in manual {
        if let Some(p) = integrate_range(points, s, e) {
            peaks.push(p);
        }
    }
    peaks.sort_by_key(|p| p.apex);
    let total: f64 = peaks.iter().map(|p| p.area).sum();
    for p in peaks.iter_mut() {
        p.pct = if total > 0.0 { p.area / total * 100.0 } else { 0.0 };
    }
    peaks
}

/// Index of the data point nearest to a retention time.
pub fn nearest_index(points: &[Point], t: f64) -> usize {
    let idx = points.partition_point(|p| p.rt < t);
    if idx == 0 {
        return 0;
    }
    if idx >= points.len() {
        return points.len() - 1;
    }
    if (points[idx].rt - t).abs() < (t - points[idx - 1].rt).abs() {
        idx
    } else {
        idx - 1
    }
}
