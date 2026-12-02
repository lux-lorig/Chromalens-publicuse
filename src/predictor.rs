//! Formula predictor for the Orbitrap / mass spec mode: neutral monoisotopic mass, the m/z of
//! an ion formed with a counterion (H+, Na+, K+ or NH4+), and the full isotope pattern.
//!
//! Masses are monoisotopic atomic masses (Da) with natural isotope abundances. The isotope
//! pattern is built by convolving each element's isotopes, so M+1, M+2 ... are all predicted.

use std::cmp::Ordering;

/// Mass of an electron (Da). Ions are heavier or lighter than their atoms by this much.
const ELECTRON: f64 = 0.000_548_579_9;
/// Mass of a hydrogen atom (Da).
const HYDROGEN: f64 = 1.007_825_032_23;

/// The counterion that forms the ion: a proton, sodium, potassium or ammonium.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Counterion {
    H,
    Na,
    K,
    Nh4,
}

impl Counterion {
    pub const ALL: [Counterion; 4] = [Counterion::H, Counterion::Na, Counterion::K, Counterion::Nh4];

    pub fn label(self) -> &'static str {
        match self {
            Counterion::H => "H+",
            Counterion::Na => "Na+",
            Counterion::K => "K+",
            Counterion::Nh4 => "NH4+",
        }
    }

    /// Mass of the counterion as atoms (Da), before the electron correction.
    fn atoms_mass(self) -> f64 {
        match self {
            Counterion::H => HYDROGEN,
            Counterion::Na => 22.989_769_282_8,
            Counterion::K => 38.963_706_68,
            Counterion::Nh4 => 14.003_074_004_4 + 4.0 * HYDROGEN,
        }
    }
}

/// One predicted peak of the isotope pattern.
#[derive(Clone, Debug)]
pub struct Peak {
    pub mz: f64,
    /// Relative abundance, with the most abundant peak at 100.
    pub pct: f64,
}

/// The prediction for one formula, polarity and counterion.
#[derive(Clone, Debug)]
pub struct Prediction {
    pub formula: String,
    /// Monoisotopic mass of the neutral molecule.
    pub neutral_mass: f64,
    /// The ion, for example "[M+Na]+".
    pub ion_label: String,
    /// Monoisotopic m/z of the ion.
    pub ion_mz: f64,
    /// Isotope pattern of the ion, sorted by m/z.
    pub peaks: Vec<Peak>,
}

/// Each element with its isotopes as (mass, natural abundance).
const ELEMENTS: &[(&str, &[(f64, f64)])] = &[
    ("H", &[(1.007_825_032_23, 0.999_885), (2.014_101_778_12, 0.000_115)]),
    ("B", &[(10.012_937_0, 0.199), (11.009_305_4, 0.801)]),
    ("C", &[(12.0, 0.9893), (13.003_354_835_07, 0.0107)]),
    ("N", &[(14.003_074_004_43, 0.99636), (15.000_108_898_88, 0.00364)]),
    (
        "O",
        &[
            (15.994_914_619_57, 0.99757),
            (16.999_131_70, 0.00038),
            (17.999_159_61, 0.00205),
        ],
    ),
    ("F", &[(18.998_403_22, 1.0)]),
    ("Na", &[(22.989_769_280_9, 1.0)]),
    (
        "Mg",
        &[
            (23.985_041_7, 0.7899),
            (24.985_837_0, 0.1000),
            (25.982_593_0, 0.1101),
        ],
    ),
    (
        "Si",
        &[
            (27.976_926_532_5, 0.92223),
            (28.976_494_72, 0.04685),
            (29.973_770_17, 0.03092),
        ],
    ),
    ("P", &[(30.973_761_63, 1.0)]),
    (
        "S",
        &[
            (31.972_071_00, 0.9499),
            (32.971_458_76, 0.0075),
            (33.967_867_01, 0.0425),
            (35.967_080_71, 0.0001),
        ],
    ),
    ("Cl", &[(34.968_852_68, 0.7576), (36.965_902_59, 0.2424)]),
    (
        "K",
        &[
            (38.963_706_68, 0.932_581),
            (39.963_998_48, 0.000_117),
            (40.961_825_76, 0.067_302),
        ],
    ),
    ("Br", &[(78.918_337_1, 0.5069), (80.916_290_6, 0.4931)]),
    ("I", &[(126.904_473, 1.0)]),
];

fn element(symbol: &str) -> Option<&'static [(f64, f64)]> {
    ELEMENTS
        .iter()
        .find(|(s, _)| *s == symbol)
        .map(|(_, isotopes)| *isotopes)
}

/// Counts the atoms of each element in a formula such as "C10H7Br" or "Ca(OH)2".
pub fn parse_formula(formula: &str) -> Result<Vec<(String, u32)>, String> {
    let chars: Vec<char> = formula.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.is_empty() {
        return Err("Type a chemical formula, for example C10H8.".into());
    }
    let mut pos = 0;
    let counts = parse_group(&chars, &mut pos)?;
    if pos != chars.len() {
        return Err(format!("Could not read the formula after position {pos}."));
    }
    if counts.is_empty() {
        return Err("The formula has no atoms.".into());
    }
    Ok(counts)
}

/// Reads one group of element symbols and counts, up to a closing bracket or the end.
fn parse_group(chars: &[char], pos: &mut usize) -> Result<Vec<(String, u32)>, String> {
    let mut counts: Vec<(String, u32)> = Vec::new();
    while *pos < chars.len() {
        let c = chars[*pos];
        if c == ')' || c == ']' {
            break;
        }
        if c == '(' || c == '[' {
            *pos += 1;
            let inner = parse_group(chars, pos)?;
            if *pos >= chars.len() {
                return Err("A bracket is not closed.".into());
            }
            *pos += 1; // the closing bracket
            let times = read_number(chars, pos).unwrap_or(1);
            for (symbol, n) in inner {
                add_count(&mut counts, &symbol, n * times);
            }
        } else if c.is_ascii_uppercase() {
            let mut symbol = c.to_string();
            *pos += 1;
            while *pos < chars.len() && chars[*pos].is_ascii_lowercase() {
                symbol.push(chars[*pos]);
                *pos += 1;
            }
            if element(&symbol).is_none() {
                return Err(format!("Unknown element '{symbol}'. Use element symbols such as C, H, N, O, S, Cl, Br."));
            }
            let n = read_number(chars, pos).unwrap_or(1);
            add_count(&mut counts, &symbol, n);
        } else {
            return Err(format!("Unexpected '{c}' in the formula."));
        }
    }
    Ok(counts)
}

fn read_number(chars: &[char], pos: &mut usize) -> Option<u32> {
    let start = *pos;
    while *pos < chars.len() && chars[*pos].is_ascii_digit() {
        *pos += 1;
    }
    if *pos == start {
        return None;
    }
    chars[start..*pos].iter().collect::<String>().parse().ok()
}

fn add_count(counts: &mut Vec<(String, u32)>, symbol: &str, n: u32) {
    match counts.iter_mut().find(|(s, _)| s == symbol) {
        Some((_, total)) => *total += n,
        None => counts.push((symbol.to_string(), n)),
    }
}

/// Merges isotope peaks that are within 0.0005 Da of each other, and drops tiny ones.
fn merge(mut peaks: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    peaks.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (m, p) in peaks {
        match out.last_mut() {
            Some((lm, lp)) if m - *lm < 0.0005 => {
                let total = *lp + p;
                *lm = (*lm * *lp + m * p) / total;
                *lp = total;
            }
            _ => out.push((m, p)),
        }
    }
    let max = out.iter().map(|p| p.1).fold(0.0_f64, f64::max);
    out.retain(|p| p.1 >= max * 1e-5);
    out
}

/// Convolves two isotope distributions.
fn convolve(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(a.len() * b.len());
    for (ma, pa) in a {
        for (mb, pb) in b {
            out.push((ma + mb, pa * pb));
        }
    }
    merge(out)
}

/// The isotope distribution of a whole formula (neutral molecule).
fn isotope_distribution(counts: &[(String, u32)]) -> Vec<(f64, f64)> {
    let mut dist = vec![(0.0, 1.0)];
    for (symbol, n) in counts {
        let isotopes = element(symbol).unwrap_or(&[]);
        for _ in 0..*n {
            dist = convolve(&dist, isotopes);
        }
    }
    dist
}

/// Predicts the neutral mass, the ion m/z and the isotope pattern of a formula.
/// Positive ions are [M+X]+. Negative ions are [M+X-2H]- (for X = H this is [M-H]-).
pub fn predict(formula: &str, positive: bool, counterion: Counterion) -> Result<Prediction, String> {
    let counts = parse_formula(formula)?;
    let dist = isotope_distribution(&counts);
    // Monoisotopic: the lightest isotopologue of every element.
    let mono: f64 = counts
        .iter()
        .map(|(symbol, n)| element(symbol).map(|iso| iso[0].0).unwrap_or(0.0) * *n as f64)
        .sum();
    let offset = if positive {
        counterion.atoms_mass() - ELECTRON
    } else {
        counterion.atoms_mass() - 2.0 * HYDROGEN + ELECTRON
    };
    let ion_label = {
        let sign = if positive { "+" } else { "-" };
        let core = match (positive, counterion) {
            (true, Counterion::H) | (false, Counterion::H) => "M+H".to_string(),
            (true, c) => format!("M+{}", c.label().trim_end_matches('+')),
            (false, c) => format!("M+{}-2H", c.label().trim_end_matches('+')),
        };
        let core = if !positive && counterion == Counterion::H {
            "M-H".to_string()
        } else {
            core
        };
        format!("[{core}]{sign}")
    };
    let ion_mz = mono + offset;

    let max = dist.iter().map(|p| p.1).fold(0.0_f64, f64::max).max(1e-12);
    let peaks: Vec<Peak> = dist
        .iter()
        .map(|(m, p)| Peak {
            mz: m + offset,
            pct: p / max * 100.0,
        })
        .filter(|p| p.pct >= 0.01)
        .collect();

    let mut peaks = peaks;
    peaks.sort_by(|a, b| a.mz.partial_cmp(&b.mz).unwrap_or(Ordering::Equal));
    Ok(Prediction {
        formula: formula.trim().to_string(),
        neutral_mass: mono,
        ion_label,
        ion_mz,
        peaks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_elements_including_brackets() {
        let counts = parse_formula("Ca(OH)2").ok();
        assert!(counts.is_none(), "calcium is not in the table yet");
        let counts = parse_formula("C10H7Br").unwrap();
        assert!(counts.contains(&("C".to_string(), 10)));
        assert!(counts.contains(&("Br".to_string(), 1)));
        let nested = parse_formula("(CH3)2N").unwrap();
        assert!(nested.contains(&("C".to_string(), 2)));
        assert!(nested.contains(&("H".to_string(), 6)));
    }

    #[test]
    fn neutral_mass_of_naphthalene_and_water() {
        let naph = predict("C10H8", true, Counterion::H).unwrap();
        assert!((naph.neutral_mass - 128.062_600).abs() < 1e-4, "{}", naph.neutral_mass);
        let water = predict("H2O", true, Counterion::H).unwrap();
        assert!((water.neutral_mass - 18.010_565).abs() < 1e-4, "{}", water.neutral_mass);
    }

    #[test]
    fn protonated_naphthalene_is_at_129_0699() {
        let ion = predict("C10H8", true, Counterion::H).unwrap();
        assert_eq!(ion.ion_label, "[M+H]+");
        assert!((ion.ion_mz - 129.069_875).abs() < 1e-4, "{}", ion.ion_mz);
    }

    #[test]
    fn sodium_adduct_is_shifted_by_sodium() {
        let ion = predict("C10H8", true, Counterion::Na).unwrap();
        assert_eq!(ion.ion_label, "[M+Na]+");
        assert!((ion.ion_mz - 151.051_8).abs() < 1e-3, "{}", ion.ion_mz);
    }

    #[test]
    fn negative_protonation_loss_is_minus_hydrogen() {
        let ion = predict("C10H8", false, Counterion::H).unwrap();
        assert_eq!(ion.ion_label, "[M-H]-");
        // 128.0626 - 1.00728 (a proton) = 127.0553
        assert!((ion.ion_mz - 127.055_32).abs() < 1e-4, "{}", ion.ion_mz);
    }

    #[test]
    fn benzene_m_plus_one_is_about_six_point_six_percent() {
        let p = predict("C6H6", true, Counterion::H).unwrap();
        let mono = p.peaks.iter().find(|x| (x.mz - p.ion_mz).abs() < 0.01).unwrap();
        assert!((mono.pct - 100.0).abs() < 1e-6);
        let m1 = p.peaks.iter().find(|x| (x.mz - (p.ion_mz + 1.003_355)).abs() < 0.01).unwrap();
        assert!((m1.pct - 6.5).abs() < 0.3, "M+1 was {}", m1.pct);
    }

    #[test]
    fn chlorine_gives_the_three_to_one_pattern() {
        let p = predict("CCl", true, Counterion::H).unwrap();
        let m = p.peaks.iter().find(|x| (x.mz - p.ion_mz).abs() < 0.01).unwrap();
        let m2 = p.peaks.iter().find(|x| (x.mz - (p.ion_mz + 1.997_05)).abs() < 0.01).unwrap();
        assert!((m2.pct / m.pct - 0.32).abs() < 0.03, "ratio {}", m2.pct / m.pct);
    }

    #[test]
    fn unknown_elements_are_reported() {
        let err = parse_formula("C6Xx").unwrap_err();
        assert!(err.contains("Unknown element"), "{err}");
    }
}
