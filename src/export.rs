//! Writes Excel (.xlsx) and CSV files.
//!
//! `export_figure` writes one figure: the chromatogram with the position of every marked
//! spot, and under it the mass spectrum of each spot with its strongest peaks labelled.
//! `export_spots_xlsx` / `export_spots_csv` write the abundance table of every marked spot.
//! Excel cells and charts use Arial 12 pt. CSV files carry no font, so they are plain text.

use crate::agilent::MsScan;
use rust_xlsxwriter::{
    Chart, ChartDataLabel, ChartFont, ChartFormat, ChartLine, ChartMarker, ChartType, Color,
    Format, Workbook, XlsxError,
};
use std::fmt::Write as _;
use std::path::Path;

/// Line colours, as 0xRRGGBB.
const SPECTRUM_RGB: u32 = 0x6B4FA0;
const MARK_RGB: u32 = 0xC99A3D;
/// Peaks at least this share of the base peak get a label.
const LABEL_SHARE_PCT: f64 = 100.0 / 3.0;
/// Two shown labels are never closer than this many m/z, so their text does not overlap.
const LABEL_SPACING_MZ: f64 = 5.0;

/// Which candidate labels to show, given (m/z, share %) in order. The strongest peak is taken
/// first; a peak within `LABEL_SPACING_MZ` of a label already shown is left unlabelled.
fn shown_labels(candidates: &[(f64, f64)]) -> Vec<bool> {
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by(|&a, &b| {
        candidates[b]
            .1
            .partial_cmp(&candidates[a].1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut shown = vec![false; candidates.len()];
    let mut kept: Vec<f64> = Vec::new();
    for i in order {
        let mz = candidates[i].0;
        if kept.iter().all(|k| (k - mz).abs() >= LABEL_SPACING_MZ) {
            shown[i] = true;
            kept.push(mz);
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::shown_labels;

    #[test]
    fn crowded_labels_keep_the_stronger_peak() {
        // The M1 spectrum from the pictures: 245 and 247 touch, and so do 260 and 262.
        let peaks = [(245.01, 100.0), (247.01, 98.0), (260.02, 71.0), (262.02, 70.0), (165.08, 66.0)];
        assert_eq!(shown_labels(&peaks), vec![true, false, true, false, true]);
    }

    #[test]
    fn a_lone_peak_is_always_labelled() {
        assert_eq!(shown_labels(&[(100.0, 40.0)]), vec![true]);
        assert!(shown_labels(&[]).is_empty());
    }
}
/// Columns used on the Spots sheet for each spot.
const SPOT_COLUMNS: u16 = 8;

/// One marked spot to export.
pub struct Spot<'a> {
    pub label: String,
    pub rt: f64,
    pub scan: &'a MsScan,
}

fn arial() -> Format {
    Format::new().set_font_name("Arial").set_font_size(12.0)
}

fn arial_font() -> ChartFont {
    let mut font = ChartFont::new();
    font.set_name("Arial");
    font.set_size(12.0);
    font
}

/// Ions as (m/z, abundance, abundance % of the base peak), sorted by m/z.
fn ion_rows(scan: &MsScan) -> Vec<(f64, f64, f64)> {
    let base = scan.intensity.iter().cloned().fold(1e-9_f64, f64::max);
    let mut rows: Vec<(f64, f64, f64)> = scan
        .mz
        .iter()
        .zip(scan.intensity.iter())
        .map(|(mz, v)| (*mz, *v, v / base * 100.0))
        .collect();
    rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    rows
}

/// A line format with the line hidden (used for series we do not want drawn).
fn hidden_line_format() -> ChartFormat {
    let mut f = ChartFormat::new();
    f.set_line(ChartLine::new().set_hidden(true));
    f
}

/// A thin solid line format.
fn thin_line_format(rgb: u32, width: f64) -> ChartFormat {
    let mut f = ChartFormat::new();
    f.set_line(ChartLine::new().set_color(Color::RGB(rgb)).set_width(width));
    f
}

/// No gridlines anywhere. The baseline (horizontal axis line) stays visible.
fn style_axes(chart: &mut Chart) {
    chart.x_axis().set_major_gridlines(false);
    chart.x_axis().set_minor_gridlines(false);
    chart.y_axis().set_major_gridlines(false);
    chart.y_axis().set_minor_gridlines(false);
    chart.x_axis().set_font(&arial_font());
    chart.y_axis().set_font(&arial_font());
    chart.title().set_font(&arial_font());
    chart.legend().set_font(&arial_font());
}

/// Writes the figure: the chromatogram with every marked spot, then one mass spectrum per
/// spot, each with its strongest peaks labelled. `spots` must not be empty.
pub fn export_figure(
    path: &Path,
    run_name: &str,
    chromatogram: &[(f64, f64)],
    spots: &[Spot],
) -> Result<(), XlsxError> {
    let mut workbook = Workbook::new();
    let cell = arial();
    let n = chromatogram.len() as u32;
    let max_tic = chromatogram.iter().map(|p| p.1).fold(1.0_f64, f64::max);

    // Sheet "Chromatogram": the trace, then two points per spot marking its time.
    {
        let sheet = workbook.add_worksheet();
        sheet.set_name("Chromatogram")?;
        sheet.write_string_with_format(0, 0, "RT (min)", &cell)?;
        sheet.write_string_with_format(0, 1, "TIC", &cell)?;
        for (i, (rt, tic)) in chromatogram.iter().enumerate() {
            let row = (i + 1) as u32;
            sheet.write_number_with_format(row, 0, *rt, &cell)?;
            sheet.write_number_with_format(row, 1, *tic, &cell)?;
        }
        for (k, spot) in spots.iter().enumerate() {
            let x_col = (3 + 2 * k) as u16;
            let y_col = x_col + 1;
            sheet.write_string_with_format(0, x_col, format!("{} RT (min)", spot.label).as_str(), &cell)?;
            sheet.write_string_with_format(0, y_col, format!("{} height", spot.label).as_str(), &cell)?;
            sheet.write_number_with_format(1, x_col, spot.rt, &cell)?;
            sheet.write_number_with_format(1, y_col, 0.0, &cell)?;
            sheet.write_number_with_format(2, x_col, spot.rt, &cell)?;
            sheet.write_number_with_format(2, y_col, max_tic, &cell)?;
        }
    }

    // Sheet "Spots": for each spot, its abundance table, stick points and labelled peaks.
    let mut spot_info: Vec<(u16, u32, u32)> = Vec::new(); // (first column, stick last row, label count)
    {
        let sheet = workbook.add_worksheet();
        sheet.set_name("Spots")?;
        for (k, spot) in spots.iter().enumerate() {
            let base = SPOT_COLUMNS * k as u16;
            let headers = [
                format!("{} m/z", spot.label),
                format!("{} abundance", spot.label),
                format!("{} abundance %", spot.label),
                "Stick m/z".to_string(),
                "Stick abundance %".to_string(),
                "Label m/z".to_string(),
                "Label abundance %".to_string(),
            ];
            for (c, h) in headers.iter().enumerate() {
                sheet.write_string_with_format(0, base + c as u16, h.as_str(), &cell)?;
            }
            let rows = ion_rows(spot.scan);
            let mut stick_row: u32 = 1;
            let mut label_row: u32 = 1;
            for (i, (mz, v, pct)) in rows.iter().enumerate() {
                let row = (i + 1) as u32;
                sheet.write_number_with_format(row, base, *mz, &cell)?;
                sheet.write_number_with_format(row, base + 1, *v, &cell)?;
                sheet.write_number_with_format(row, base + 2, *pct, &cell)?;
                // Each ion is a stick: a zero point, the abundance point, then a blank row.
                sheet.write_number_with_format(stick_row, base + 3, *mz, &cell)?;
                sheet.write_number_with_format(stick_row, base + 4, 0.0, &cell)?;
                sheet.write_number_with_format(stick_row + 1, base + 3, *mz, &cell)?;
                sheet.write_number_with_format(stick_row + 1, base + 4, *pct, &cell)?;
                stick_row += 3;
                if *pct >= LABEL_SHARE_PCT {
                    sheet.write_number_with_format(label_row, base + 5, *mz, &cell)?;
                    sheet.write_number_with_format(label_row, base + 6, *pct, &cell)?;
                    label_row += 1;
                }
            }
            let stick_last = stick_row.saturating_sub(2).max(1);
            spot_info.push((base, stick_last, label_row - 1));
        }
    }

    // Sheet "Figure": the chromatogram on top, one mass spectrum per spot underneath.
    let top_title = format!("Chromatogram · {run_name} · {} marked spot(s)", spots.len());
    let mut top = Chart::new(ChartType::ScatterStraight);
    top.title().set_name(top_title.as_str());
    top.x_axis().set_name("Retention time (min)");
    top.y_axis().set_name("TIC");
    let last = n;
    let mut trace_line = thin_line_format(SPECTRUM_RGB, 1.0);
    top.add_series()
        .set_name("TIC")
        .set_categories(("Chromatogram", 1u32, 0u16, last, 0u16))
        .set_values(("Chromatogram", 1u32, 1u16, last, 1u16))
        .set_format(&mut trace_line)
        .set_marker(&ChartMarker::new().set_none());
    for (k, spot) in spots.iter().enumerate() {
        let x_col = (3 + 2 * k) as u16;
        let y_col = x_col + 1;
        let labels = [
            ChartDataLabel::new().set_hidden().to_custom(),
            ChartDataLabel::new()
                .set_value(spot.label.as_str())
                .set_font(&arial_font())
                .to_custom(),
        ];
        let mut mark_line = thin_line_format(MARK_RGB, 1.25);
        top.add_series()
            .set_name(spot.label.as_str())
            .set_categories(("Chromatogram", 1u32, x_col, 2u32, x_col))
            .set_values(("Chromatogram", 1u32, y_col, 2u32, y_col))
            .set_format(&mut mark_line)
            .set_marker(&ChartMarker::new().set_none())
            .set_custom_data_labels(&labels);
    }
    style_axes(&mut top);
    top.set_width(1200);
    top.set_height(520);

    {
        let sheet = workbook.add_worksheet();
        sheet.set_name("Figure")?;
        sheet.insert_chart(1, 0, &top)?;
        for (k, spot) in spots.iter().enumerate() {
            let (base, stick_last, label_count) = spot_info[k];
            let title = format!(
                "{} · RT {:.3} min · scan {}",
                spot.label, spot.rt, spot.scan.id
            );
            let mut chart = Chart::new(ChartType::ScatterStraight);
            chart.title().set_name(title.as_str());
            chart.x_axis().set_name("m/z");
            chart.y_axis().set_name("Abundance (% of base peak)");
            let mut stick_line = thin_line_format(SPECTRUM_RGB, 0.75);
            chart
                .add_series()
                .set_name("Spectrum")
                .set_categories(("Spots", 1u32, base + 3, stick_last, base + 3))
                .set_values(("Spots", 1u32, base + 4, stick_last, base + 4))
                .set_format(&mut stick_line)
                .set_marker(&ChartMarker::new().set_none());
            if label_count > 0 {
                // Each peak at least a third of the base peak is a candidate; crowded labels are
                // hidden, keeping the stronger peak's label (the rows above still list every peak).
                let candidates: Vec<(f64, f64)> = ion_rows(spot.scan)
                    .iter()
                    .filter(|(_, _, pct)| *pct >= LABEL_SHARE_PCT)
                    .map(|(mz, _, pct)| (*mz, *pct))
                    .collect();
                let shown = shown_labels(&candidates);
                let labels: Vec<ChartDataLabel> = candidates
                    .iter()
                    .zip(shown.iter())
                    .map(|((mz, _), show)| {
                        if *show {
                            ChartDataLabel::new()
                                .set_value(format!("{:.*}", crate::views::mz_decimals(), mz).as_str())
                                .set_font(&arial_font())
                                .to_custom()
                        } else {
                            ChartDataLabel::new().set_hidden().to_custom()
                        }
                    })
                    .collect();
                chart
                    .add_series()
                    .set_name("Labelled peaks")
                    .set_categories(("Spots", 1u32, base + 5, label_count, base + 5))
                    .set_values(("Spots", 1u32, base + 6, label_count, base + 6))
                    .set_format(&mut hidden_line_format())
                    .set_marker(&ChartMarker::new().set_none())
                    .set_custom_data_labels(&labels);
            }
            style_axes(&mut chart);
            chart.set_width(1200);
            chart.set_height(460);
            sheet.insert_chart(30 + 27 * k as u32, 0, &chart)?;
        }
    }

    workbook.save(path)?;
    Ok(())
}

/// Writes the mass spectrum of every marked spot to one Excel sheet, in Arial 12.
pub fn export_spots_xlsx(path: &Path, spots: &[Spot]) -> Result<(), XlsxError> {
    let mut workbook = Workbook::new();
    let cell = arial();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Marked spots")?;
    let mut row: u32 = 0;
    for spot in spots {
        sheet.write_string_with_format(row, 0, spot.label.as_str(), &cell)?;
        sheet.write_string_with_format(row, 1, "RT (min)", &cell)?;
        sheet.write_number_with_format(row, 2, spot.rt, &cell)?;
        sheet.write_string_with_format(row, 3, "Scan", &cell)?;
        sheet.write_number_with_format(row, 4, spot.scan.id as f64, &cell)?;
        row += 1;
        for (col, header) in ["m/z", "Abundance", "Abundance %"].iter().enumerate() {
            sheet.write_string_with_format(row, col as u16, *header, &cell)?;
        }
        row += 1;
        for (mz, v, pct) in ion_rows(spot.scan) {
            sheet.write_number_with_format(row, 0, mz, &cell)?;
            sheet.write_number_with_format(row, 1, v, &cell)?;
            sheet.write_number_with_format(row, 2, pct, &cell)?;
            row += 1;
        }
        row += 1; // a blank row between spots
    }
    workbook.save(path)?;
    Ok(())
}

/// Writes the mass spectrum of every marked spot to a CSV file. CSV has no font setting.
pub fn export_spots_csv(path: &Path, spots: &[Spot]) -> std::io::Result<()> {
    let mut text = String::new();
    for spot in spots {
        let _ = writeln!(text, "{},RT (min),{:.4},Scan,{}", spot.label, spot.rt, spot.scan.id);
        let _ = writeln!(text, "m/z,Abundance,Abundance %");
        for (mz, v, pct) in ion_rows(spot.scan) {
            let _ = writeln!(text, "{:.*},{v:.2},{pct:.4}", crate::views::mz_decimals(), mz);
        }
        text.push('\n');
    }
    std::fs::write(path, text)
}

/// Writes the given spectra to an Excel workbook: a summary sheet, one data sheet with
/// m/z and relative-intensity columns for each spectrum, and a scatter chart of all of them.
/// Used by the command-line `--export-d` option.
pub fn export_spectra(path: &Path, spectra: &[(&MsScan, String)]) -> Result<(), XlsxError> {
    let mut workbook = Workbook::new();

    {
        let summary = workbook.add_worksheet();
        summary.set_name("Summary")?;
        for (col, header) in ["Spectrum", "Scan", "RT (min)", "Base m/z", "Base intensity", "TIC"]
            .iter()
            .enumerate()
        {
            summary.write_string(0, col as u16, *header)?;
        }
        for (r, (scan, label)) in spectra.iter().enumerate() {
            let row = (r + 1) as u32;
            summary.write_string(row, 0, label.as_str())?;
            summary.write_number(row, 1, scan.id as f64)?;
            summary.write_number(row, 2, scan.rt_min)?;
            summary.write_number(row, 3, scan.base_mz)?;
            summary.write_number(row, 4, scan.base_intensity)?;
            summary.write_number(row, 5, scan.tic)?;
        }
    }

    let sheet = workbook.add_worksheet();
    sheet.set_name("Spectra")?;
    let mut chart = Chart::new(ChartType::ScatterStraight);
    chart.x_axis().set_name("m/z");
    chart.y_axis().set_name("Relative intensity (%)");

    for (k, (scan, label)) in spectra.iter().enumerate() {
        if scan.mz.is_empty() {
            continue;
        }
        let x_col = (2 * k) as u16;
        let y_col = x_col + 1;
        let x_header = format!("{label} m/z");
        let y_header = format!("{label} rel. %");
        sheet.write_string(0, x_col, x_header.as_str())?;
        sheet.write_string(0, y_col, y_header.as_str())?;

        let base = scan.intensity.iter().cloned().fold(1e-9_f64, f64::max);
        let mut row: u32 = 1;
        for (mz, inten) in scan.mz.iter().zip(scan.intensity.iter()) {
            let pct = inten / base * 100.0;
            sheet.write_number(row, x_col, *mz)?;
            sheet.write_number(row, y_col, 0.0)?;
            sheet.write_number(row + 1, x_col, *mz)?;
            sheet.write_number(row + 1, y_col, pct)?;
            row += 3; // the blank row breaks the line between sticks
        }
        let last_row = row - 2;

        chart
            .add_series()
            .set_name(label.as_str())
            .set_categories(("Spectra", 1u32, x_col, last_row, x_col))
            .set_values(("Spectra", 1u32, y_col, last_row, y_col));
    }

    sheet.insert_chart(1, (2 * spectra.len() + 1) as u16, &chart)?;
    workbook.save(path)?;
    Ok(())
}
