//! Reader for Agilent MassHunter / ChemStation GC/MS run folders (the "<name>.D" folders).
//!
//! Layout learned from the run folder (AcqData/MSScan.bin, AcqData/MSPeak.bin):
//! - MSScan.bin: a 160-byte header, then one 184-byte record per scan. All numbers are
//!   little-endian. Record fields follow the MSScanBin schema in the run folder.
//! - Each record's spectrum points to MSPeak.bin. For format 1 the block holds
//!   `point_count` m/z values (f64) followed by `point_count` intensities (f64).

use std::path::Path;

const HEADER_LEN: usize = 160;
const RECORD_LEN: usize = 184;
const SPECTRUM_FORMAT_CENTROID: i32 = 1;

#[derive(Clone, Debug)]
pub struct MsScan {
    pub id: i32,
    /// Retention time in minutes.
    pub rt_min: f64,
    #[allow(dead_code)]
    pub ms_level: i32,
    /// Total ion count for this scan (matches the TIC export).
    pub tic: f64,
    pub base_mz: f64,
    pub base_intensity: f64,
    pub mz: Vec<f64>,
    pub intensity: Vec<f64>,
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn i64_at(b: &[u8], o: usize) -> i64 {
    i64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn f64_at(b: &[u8], o: usize) -> f64 {
    f64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// True when the folder holds the scan index that this reader needs.
pub fn is_d_folder(dir: &Path) -> bool {
    dir.join("AcqData").join("MSScan.bin").is_file()
}

/// Reads every scan (with its mass spectrum) from an Agilent .D run folder.
pub fn load_d_folder(dir: &Path) -> Result<Vec<MsScan>, String> {
    let acq = dir.join("AcqData");
    let scan_bytes = std::fs::read(acq.join("MSScan.bin"))
        .map_err(|e| format!("Could not read AcqData/MSScan.bin: {e}"))?;
    let peak_bytes = std::fs::read(acq.join("MSPeak.bin")).unwrap_or_default();

    if scan_bytes.len() < HEADER_LEN || (scan_bytes.len() - HEADER_LEN) % RECORD_LEN != 0 {
        return Err("MSScan.bin has an unexpected size, so this run is not read yet.".into());
    }
    let count = (scan_bytes.len() - HEADER_LEN) / RECORD_LEN;
    let mut scans = Vec::with_capacity(count);

    for i in 0..count {
        let r = HEADER_LEN + i * RECORD_LEN;
        let p = r + 132; // first spectrum parameter block
        let format = i32_at(&scan_bytes, p);
        let offset = i64_at(&scan_bytes, p + 4).max(0) as usize;
        let byte_count = i32_at(&scan_bytes, p + 12).max(0) as usize;
        let point_count = i32_at(&scan_bytes, p + 16).max(0) as usize;

        let (mz, intensity) = if format == SPECTRUM_FORMAT_CENTROID
            && byte_count == 16 * point_count
            && offset + byte_count <= peak_bytes.len()
        {
            let mz: Vec<f64> = (0..point_count)
                .map(|k| f64_at(&peak_bytes, offset + 8 * k))
                .collect();
            let intensity: Vec<f64> = (0..point_count)
                .map(|k| f64_at(&peak_bytes, offset + 8 * point_count + 8 * k))
                .collect();
            (mz, intensity)
        } else {
            (Vec::new(), Vec::new())
        };

        scans.push(MsScan {
            id: i32_at(&scan_bytes, r),
            rt_min: f64_at(&scan_bytes, r + 12),
            ms_level: i32_at(&scan_bytes, r + 20),
            tic: f64_at(&scan_bytes, r + 28),
            base_mz: f64_at(&scan_bytes, r + 36),
            base_intensity: f64_at(&scan_bytes, r + 44),
            mz,
            intensity,
        });
    }
    Ok(scans)
}
