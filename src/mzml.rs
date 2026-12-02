//! Reader for mzML files: the open mass spectrometry format. Xcalibur (Thermo Orbitrap) and
//! ProteoWizard MSConvert can export a RAW run to mzML.
//!
//! Each `<spectrum>` gives its MS level, scan start time, total ion current and the m/z and
//! intensity arrays (32 or 64 bit floats, optionally zlib compressed, stored as base64).

use crate::agilent::MsScan;
use base64::Engine;
use std::io::Read;
use std::path::Path;

/// Reads every spectrum from an mzML file.
pub fn load_mzml(path: &Path) -> Result<Vec<MsScan>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read the mzML file: {e}"))?;
    parse_mzml(&String::from_utf8_lossy(&bytes))
}

/// Parses the text of an mzML file.
pub fn parse_mzml(text: &str) -> Result<Vec<MsScan>, String> {
    let mut scans = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<spectrum ") {
        let after = &rest[start..];
        let Some(end) = after.find("</spectrum>") else {
            break;
        };
        scans.push(parse_spectrum(&after[..end], scans.len() + 1)?);
        rest = &after[end + "</spectrum>".len()..];
    }
    if scans.is_empty() {
        return Err("No spectra were found in this mzML file.".into());
    }
    Ok(scans)
}

struct CvParam {
    accession: String,
    value: String,
    unit: String,
}

fn attr(tag: &str, name: &str) -> String {
    let key = format!("{name}=\"");
    match tag.find(&key) {
        Some(i) => {
            let v = &tag[i + key.len()..];
            v[..v.find('"').unwrap_or(v.len())].to_string()
        }
        None => String::new(),
    }
}

/// Every `<cvParam>` tag in a piece of XML.
fn cv_params(text: &str) -> Vec<CvParam> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(s) = rest.find("<cvParam ") {
        let tag_start = &rest[s..];
        let end = tag_start.find('>').unwrap_or(tag_start.len());
        let tag = &tag_start[..end];
        out.push(CvParam {
            accession: attr(tag, "accession"),
            value: attr(tag, "value"),
            unit: format!("{} {}", attr(tag, "unitName"), attr(tag, "unitAccession")),
        });
        rest = &tag_start[end..];
    }
    out
}

fn parse_spectrum(block: &str, id: usize) -> Result<MsScan, String> {
    let header_end = block.find("<binaryDataArray ").unwrap_or(block.len());
    let header = &block[..header_end];

    let mut ms_level = 1;
    let mut rt_min = 0.0;
    let mut tic: Option<f64> = None;
    let mut base_mz: Option<f64> = None;
    let mut base_intensity: Option<f64> = None;
    for cv in cv_params(header) {
        match cv.accession.as_str() {
            "MS:1000511" => ms_level = cv.value.parse().unwrap_or(1),
            "MS:1000016" => {
                let v: f64 = cv.value.parse().unwrap_or(0.0);
                let seconds = cv.unit.contains("second") || cv.unit.contains("UO:0000010");
                rt_min = if seconds { v / 60.0 } else { v };
            }
            "MS:1000285" => tic = cv.value.parse().ok(),
            "MS:1000504" => base_mz = cv.value.parse().ok(),
            "MS:1000505" => base_intensity = cv.value.parse().ok(),
            _ => {}
        }
    }

    let mut mz: Vec<f64> = Vec::new();
    let mut intensity: Vec<f64> = Vec::new();
    let mut arrays = &block[header_end..];
    while let Some(s) = arrays.find("<binaryDataArray ") {
        let from = &arrays[s..];
        let end = from.find("</binaryDataArray>").unwrap_or(from.len());
        let array = &from[..end];
        arrays = &from[end..];

        let mut is_mz = false;
        let mut is_intensity = false;
        let mut is_64_bit = false;
        let mut is_zlib = false;
        for cv in cv_params(array) {
            match cv.accession.as_str() {
                "MS:1000514" => is_mz = true,
                "MS:1000515" => is_intensity = true,
                "MS:1000523" => is_64_bit = true,
                "MS:1000574" => is_zlib = true,
                _ => {}
            }
        }
        let data = between(array, "<binary>", "</binary>").unwrap_or("");
        let values = decode_array(data, is_64_bit, is_zlib)?;
        if is_mz {
            mz = values;
        } else if is_intensity {
            intensity = values;
        }
    }

    let n = mz.len().min(intensity.len());
    mz.truncate(n);
    intensity.truncate(n);
    let (peak_idx, peak_value) = intensity
        .iter()
        .cloned()
        .enumerate()
        .fold((0usize, 0.0_f64), |acc, (i, v)| if v > acc.1 { (i, v) } else { acc });
    let base_mz = base_mz.unwrap_or_else(|| mz.get(peak_idx).copied().unwrap_or(0.0));
    let base_intensity = base_intensity.unwrap_or(peak_value);
    let tic = tic.unwrap_or_else(|| intensity.iter().sum());

    Ok(MsScan {
        id: id as i32,
        rt_min,
        ms_level,
        tic,
        base_mz,
        base_intensity,
        mz,
        intensity,
    })
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let s = text.find(start)? + start.len();
    let e = text[s..].find(end)? + s;
    Some(&text[s..e])
}

/// Decodes one base64 array into numbers, decompressing it first when it is zlib compressed.
fn decode_array(text: &str, is_64_bit: bool, is_zlib: bool) -> Result<Vec<f64>, String> {
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let mut raw = base64::engine::general_purpose::STANDARD
        .decode(clean.as_bytes())
        .map_err(|e| format!("Could not decode a spectrum array: {e}"))?;
    if is_zlib {
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(&raw[..])
            .read_to_end(&mut out)
            .map_err(|e| format!("Could not decompress a spectrum array: {e}"))?;
        raw = out;
    }
    if is_64_bit {
        Ok(raw
            .chunks_exact(8)
            .map(|c| f64::from_le_bytes(<[u8; 8]>::try_from(c).unwrap_or([0; 8])))
            .collect())
    } else {
        Ok(raw
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(<[u8; 4]>::try_from(c).unwrap_or([0; 4])) as f64)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_f64(values: &[f64]) -> String {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn reads_two_spectra_with_minutes_and_seconds() {
        let mz = encode_f64(&[100.0, 128.1, 150.0]);
        let inten = encode_f64(&[10.0, 100.0, 5.0]);
        let text = format!(
            r#"<mzML><run><spectrumList count="2">
<spectrum index="0" id="scan=1">
<cvParam cvRef="MS" accession="MS:1000511" name="ms level" value="1"/>
<scanList count="1"><scan>
<cvParam cvRef="MS" accession="MS:1000016" name="scan start time" value="0.5" unitCvRef="UO" unitAccession="UO:0000031" unitName="minute"/>
</scan></scanList>
<binaryDataArrayList count="2">
<binaryDataArray encodedLength="0">
<cvParam cvRef="MS" accession="MS:1000523" name="64-bit float"/>
<cvParam cvRef="MS" accession="MS:1000576" name="no compression"/>
<cvParam cvRef="MS" accession="MS:1000514" name="m/z array"/>
<binary>{mz}</binary>
</binaryDataArray>
<binaryDataArray encodedLength="0">
<cvParam cvRef="MS" accession="MS:1000523" name="64-bit float"/>
<cvParam cvRef="MS" accession="MS:1000576" name="no compression"/>
<cvParam cvRef="MS" accession="MS:1000515" name="intensity array"/>
<binary>{inten}</binary>
</binaryDataArray>
</binaryDataArrayList>
</spectrum>
<spectrum index="1" id="scan=2">
<cvParam cvRef="MS" accession="MS:1000511" name="ms level" value="1"/>
<scanList count="1"><scan>
<cvParam cvRef="MS" accession="MS:1000016" name="scan start time" value="30" unitCvRef="UO" unitAccession="UO:0000010" unitName="second"/>
</scan></scanList>
<binaryDataArrayList count="2">
<binaryDataArray encodedLength="0">
<cvParam cvRef="MS" accession="MS:1000523" name="64-bit float"/>
<cvParam cvRef="MS" accession="MS:1000576" name="no compression"/>
<cvParam cvRef="MS" accession="MS:1000514" name="m/z array"/>
<binary>{mz}</binary>
</binaryDataArray>
<binaryDataArray encodedLength="0">
<cvParam cvRef="MS" accession="MS:1000523" name="64-bit float"/>
<cvParam cvRef="MS" accession="MS:1000576" name="no compression"/>
<cvParam cvRef="MS" accession="MS:1000515" name="intensity array"/>
<binary>{inten}</binary>
</binaryDataArray>
</binaryDataArrayList>
</spectrum>
</spectrumList></run></mzML>"#
        );
        let scans = parse_mzml(&text).expect("should parse");
        assert_eq!(scans.len(), 2);
        assert!((scans[0].rt_min - 0.5).abs() < 1e-9);
        assert!((scans[1].rt_min - 0.5).abs() < 1e-9, "30 s should be 0.5 min");
        assert!((scans[0].base_mz - 128.1).abs() < 1e-9);
        assert!((scans[0].tic - 115.0).abs() < 1e-9);
        assert_eq!(scans[0].mz.len(), 3);
        assert_eq!(scans[1].ms_level, 1);
    }
}
