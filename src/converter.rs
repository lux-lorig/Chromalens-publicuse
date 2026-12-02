//! Converts Thermo .raw runs to mzML with ProteoWizard's msconvert, so the app can read them.
//!
//! Thermo's RAW format needs Thermo's own libraries, which ProteoWizard uses on Windows. The
//! app runs msconvert in the background, writes the mzML into a save folder the person can
//! choose, and then reads it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

#[cfg(windows)]
const MSCONVERT_NAME: &str = "msconvert.exe";
#[cfg(not(windows))]
const MSCONVERT_NAME: &str = "msconvert";

/// The app's settings folder on this computer.
fn config_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)?
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))?
    } else {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))?
    };
    Some(base.join("Chromalens GC-MS"))
}

/// Reads a one-line setting from the settings folder.
pub fn saved_text(name: &str) -> Option<String> {
    let text = std::fs::read_to_string(config_dir()?.join(name)).ok()?;
    let trimmed = text.trim().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Saves a one-line setting to the settings folder.
pub fn save_text(name: &str, text: &str) -> Result<(), String> {
    let dir = config_dir().ok_or("Could not find a settings folder for this computer.")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not save the setting: {e}"))?;
    std::fs::write(dir.join(name), text).map_err(|e| format!("Could not save the setting: {e}"))
}

// ---- where msconvert is -----------------------------------------------------------------

/// True when a file is msconvert itself (its name is msconvert, or msconvert.exe).
fn is_msconvert_file(path: &Path) -> bool {
    path.is_file()
        && path
            .file_stem()
            .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("msconvert"))
}

/// The msconvert location the person chose earlier, if it is still msconvert.
fn saved_msconvert() -> Option<PathBuf> {
    let path = PathBuf::from(saved_text("msconvert-location.txt")?);
    is_msconvert_file(&path).then_some(path)
}

/// Remembers where msconvert is, so it is not searched for again. Any other program is refused.
pub fn save_msconvert(path: &Path) -> Result<(), String> {
    if !is_msconvert_file(path) {
        return Err(format!(
            "{} is not msconvert. Pick msconvert.exe from the ProteoWizard folder (not FragPipe or another program).",
            path.display()
        ));
    }
    save_text("msconvert-location.txt", &path.display().to_string())
}

/// Finds msconvert: the saved location, the PATH, or a standard ProteoWizard install folder.
pub fn find_msconvert() -> Option<PathBuf> {
    if let Some(saved) = saved_msconvert() {
        return Some(saved);
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(MSCONVERT_NAME);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(v) = std::env::var_os(var) {
            roots.push(PathBuf::from(v).join("ProteoWizard"));
        }
    }
    roots.push(PathBuf::from("/usr/local/bin"));
    roots.push(PathBuf::from("/opt/homebrew/bin"));
    for root in roots {
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let candidate = entry.path().join(MSCONVERT_NAME);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        let direct = root.join(MSCONVERT_NAME);
        if direct.is_file() {
            return Some(direct);
        }
    }
    None
}

/// Searches this computer for msconvert: the usual ProteoWizard folders first, then the
/// Program Files folders and every drive, a few folders deep. Slow on a big drive, so run it in
/// a background thread. Returns the first msconvert found.
pub fn search_for_msconvert() -> Option<PathBuf> {
    if let Some(found) = find_msconvert() {
        return Some(found);
    }
    let mut budget: u32 = 300_000;
    for root in search_roots() {
        if let Some(found) = search_dir(&root, 0, 4, &mut budget) {
            return Some(found);
        }
    }
    None
}

fn search_roots() -> Vec<PathBuf> {
    if cfg!(windows) {
        let mut roots = Vec::new();
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(v) = std::env::var_os(var) {
                roots.push(PathBuf::from(v));
            }
        }
        for letter in b'C'..=b'Z' {
            let drive = PathBuf::from(format!("{}:\\", letter as char));
            if drive.exists() {
                roots.push(drive);
            }
        }
        roots
    } else {
        vec![
            PathBuf::from("/Applications"),
            PathBuf::from("/opt"),
            PathBuf::from("/usr/local"),
        ]
    }
}

fn search_dir(dir: &Path, depth: u32, max_depth: u32, budget: &mut u32) -> Option<PathBuf> {
    if depth > max_depth || *budget == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        *budget = budget.saturating_sub(1);
        if *budget == 0 {
            return None;
        }
        let path = entry.path();
        if is_msconvert_file(&path) {
            return Some(path);
        }
        if path.is_dir() && !skip_folder(&path) {
            subdirs.push(path);
        }
    }
    // Folders named like ProteoWizard are searched first.
    subdirs.sort_by_key(|p| !p.to_string_lossy().to_ascii_lowercase().contains("proteowizard"));
    for sub in subdirs {
        if let Some(found) = search_dir(&sub, depth + 1, max_depth, budget) {
            return Some(found);
        }
    }
    None
}

/// Folders the search never looks in: system folders and hidden folders.
fn skip_folder(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    name.starts_with('.')
        || matches!(
            name.as_str(),
            "windows" | "$recycle.bin" | "system volume information" | "appdata" | "node_modules"
        )
}

/// Advice shown when Windows blocks ProteoWizard's CET check.
pub fn cet_advice() -> &'static str {
    " This is a Windows check (Control-flow Enforcement Technology) that this build of ProteoWizard fails on this PC. Options: (1) install the newest ProteoWizard from its website; (2) update Windows to a stable release (this PC is on a Dev build); (3) on the instrument PC, export the run to mzML from Xcalibur and open that file here."
}

// ---- where converted files go -----------------------------------------------------------

/// The folder that the default save folder lives in: "Chromalens converted" in Documents.
pub fn default_output_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Documents").join("Chromalens converted")
}

/// The folder converted mzML files are saved to: the one the person chose, or the default.
pub fn output_folder() -> PathBuf {
    saved_text("output-folder.txt")
        .map(PathBuf::from)
        .unwrap_or_else(default_output_folder)
}

/// True when converted mzML files should go in the same folder as their RAW file.
pub fn save_next_to_raw() -> bool {
    saved_text("save-next-to-raw.txt").as_deref() == Some("1")
}

/// Remembers whether mzML files are saved next to their RAW files.
pub fn set_save_next_to_raw(on: bool) -> Result<(), String> {
    save_text("save-next-to-raw.txt", if on { "1" } else { "0" })
}

/// The folder a RAW file's mzML goes to: its own folder when that option is on, otherwise the
/// save folder.
pub fn output_folder_for(raw: &Path) -> PathBuf {
    if save_next_to_raw() {
        raw.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(output_folder)
    } else {
        output_folder()
    }
}

/// Remembers the save folder the person chose.
pub fn save_output_folder(dir: &Path) -> Result<(), String> {
    save_text("output-folder.txt", &dir.display().to_string())
}

/// Makes sure the save folder exists and that files can be written into it. Returns a
/// message the person can act on when it does not.
pub fn check_writable(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| {
        format!(
            "Could not create the save folder {} ({e}). Press 'Save folder…' and choose another.",
            dir.display()
        )
    })?;
    let probe = dir.join("chromalens-write-test.tmp");
    std::fs::write(&probe, b"test").map_err(|e| {
        format!(
            "Cannot write to {} ({e}). It may be read-only or a network drive without write access. Press 'Save folder…' and choose another.",
            dir.display()
        )
    })?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// The mzML path for a raw file inside a folder: "<name>.mzML".
pub fn mzml_path_in(raw: &Path, dir: &Path) -> PathBuf {
    let stem = raw
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "converted".into());
    dir.join(format!("{stem}.mzML"))
}

/// The converted mzML for a raw file, when one already exists in the folder and is at least
/// as new as the raw file.
pub fn up_to_date_mzml(raw: &Path, dir: &Path) -> Option<PathBuf> {
    let mzml = mzml_path_in(raw, dir);
    let mzml_time = std::fs::metadata(&mzml).ok()?.modified().ok()?;
    let raw_time = std::fs::metadata(raw).ok()?.modified().ok()?;
    (mzml_time >= raw_time).then_some(mzml)
}

// ---- running msconvert ------------------------------------------------------------------

/// The last few non-empty lines of msconvert's output, for the error message.
fn tail_of(output: &std::process::Output) -> String {
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(3);
    let tail = lines[start..].join(" | ");
    if tail.is_empty() {
        "msconvert printed nothing.".into()
    } else {
        tail
    }
}

/// Every .raw file under `root`, at any depth, sorted by path. Folders that cannot be read are
/// skipped, so one locked folder does not stop a large batch.
pub fn find_raw_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("raw")) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

// ---- ThermoRawFileParser ----------------------------------------------------------------

#[cfg(windows)]
const THERMO_PARSER_NAME: &str = "ThermoRawFileParser.exe";
#[cfg(not(windows))]
const THERMO_PARSER_NAME: &str = "ThermoRawFileParser";

/// The folder inside the "ThermoRawFileParser" folder that holds this chip's Mac build.
#[cfg(all(not(windows), target_arch = "aarch64"))]
const PARSER_CHIP_DIR: Option<&str> = Some("osx-arm64");
#[cfg(all(not(windows), not(target_arch = "aarch64")))]
const PARSER_CHIP_DIR: Option<&str> = Some("osx");
/// Windows has one build, kept directly in the "ThermoRawFileParser" folder.
#[cfg(windows)]
const PARSER_CHIP_DIR: Option<&str> = None;

/// Finds ThermoRawFileParser: the saved location, the "ThermoRawFileParser" folder next to this
/// program, or the PATH. It converts Thermo .raw files on its own, without ProteoWizard.
pub fn find_thermo_parser() -> Option<PathBuf> {
    if let Some(saved) = saved_text("thermo-parser-location.txt").map(PathBuf::from) {
        if saved.is_file() {
            return Some(saved);
        }
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        // On a Mac the package holds one build per chip (osx-arm64 and osx), so try this chip's first.
        let folder = dir.join("ThermoRawFileParser");
        let mut candidates = Vec::new();
        if let Some(chip) = PARSER_CHIP_DIR {
            candidates.push(folder.join(chip).join(THERMO_PARSER_NAME));
        }
        candidates.push(folder.join(THERMO_PARSER_NAME));
        candidates.push(dir.join(THERMO_PARSER_NAME));
        for candidate in candidates {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(THERMO_PARSER_NAME);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Remembers where ThermoRawFileParser is. Any other program is refused.
pub fn save_thermo_parser(path: &Path) -> Result<(), String> {
    let is_parser = path.is_file()
        && path
            .file_stem()
            .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case("ThermoRawFileParser"));
    if !is_parser {
        return Err(format!(
            "{} is not ThermoRawFileParser. Pick ThermoRawFileParser.exe from its folder.",
            path.display()
        ));
    }
    save_text("thermo-parser-location.txt", &path.display().to_string())
}

/// Converts a raw file with ThermoRawFileParser (mzML, written into `out_dir`).
fn run_thermo_parser(parser: &Path, raw: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    let started = SystemTime::now();
    let mut command = Command::new(parser);
    command
        .arg(format!("-i={}", raw.display()))
        .arg(format!("-o={}", out_dir.display()))
        .arg("-f=1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .map_err(|e| format!("Could not start ThermoRawFileParser: {e}"))?;
    let said = tail_of(&output);
    if !output.status.success() {
        return Err(format!("ThermoRawFileParser could not convert the file: {said}"));
    }
    finish_conversion(raw, out_dir, started, &said)
}

/// Converts a raw file with the converter that is available: ThermoRawFileParser first,
/// then ProteoWizard msconvert. Returns the mzML path.
pub fn convert_raw(raw: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    check_writable(out_dir)?;
    if let Some(parser) = find_thermo_parser() {
        return run_thermo_parser(&parser, raw, out_dir);
    }
    match find_msconvert() {
        Some(msconvert) => run_msconvert(&msconvert, raw, out_dir),
        None => Err("No converter found. Get ThermoRawFileParser (in the ThermoRawFileParser folder next to this program) or ProteoWizard msconvert.".into()),
    }
}

/// Runs msconvert on a raw file, writing the mzML into `out_dir`, and returns the mzML path.
/// Centroids the spectra (peak picking) so the files stay a sensible size.
pub fn run_msconvert(msconvert: &Path, raw: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    check_writable(out_dir)?;
    let started = SystemTime::now();
    let mut command = Command::new(msconvert);
    command
        .arg(raw)
        .arg("--mzML")
        .arg("--zlib")
        .args(["--filter", "peakPicking true 1-"])
        .arg("-o")
        .arg(out_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window pops up while converting.
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .map_err(|e| format!("Could not start msconvert: {e}"))?;
    let said = tail_of(&output);
    if !output.status.success() {
        let advice = if said.contains("CET") { cet_advice() } else { "" };
        return Err(format!("msconvert could not convert the file: {said}.{advice}"));
    }
    finish_conversion(raw, out_dir, started, &said)
}

/// After a converter has run: the mzML it should have written, or a clear message.
fn finish_conversion(
    raw: &Path,
    out_dir: &Path,
    started: SystemTime,
    said: &str,
) -> Result<PathBuf, String> {
    // The usual name first, then any mzML written during this run (the converter may name it
    // differently when the input name has extra dots or spaces).
    let expected = mzml_path_in(raw, out_dir);
    if expected.is_file() {
        return Ok(expected);
    }
    let fresh = std::fs::read_dir(out_dir).ok().and_then(|entries| {
        entries
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                let is_mzml = p
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("mzml"));
                let recent = std::fs::metadata(p)
                    .and_then(|m| m.modified())
                    .map(|t| t + Duration::from_secs(5) >= started)
                    .unwrap_or(false);
                is_mzml && recent
            })
    });
    fresh.ok_or_else(|| {
        format!(
            "The converter finished, but no mzML file was written to {}. It said: {said}. Check that this folder is writable (not a read-only network drive), or press 'Save folder…' and choose another.",
            out_dir.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mzml_is_named_after_the_raw_file_in_the_save_folder() {
        let raw = Path::new("X:/ESIMS data/AJL.raw");
        let dir = Path::new("C:/Users/me/Documents/Chromalens converted");
        assert_eq!(
            mzml_path_in(raw, dir),
            Path::new("C:/Users/me/Documents/Chromalens converted/AJL.mzML")
        );
    }

    #[test]
    fn a_missing_msconvert_is_reported_clearly() {
        let missing = Path::new("definitely-not-here/msconvert");
        let dir = std::env::temp_dir().join("chromalens-test-output");
        let err = run_msconvert(missing, Path::new("AJL.raw"), &dir).unwrap_err();
        assert!(err.starts_with("Could not start msconvert"), "{err}");
    }

    /// Converts the example run in the inbox with ThermoRawFileParser and reads the result.
    /// Run with: cargo test -- --ignored
    #[test]
    #[ignore]
    fn converts_the_inbox_raw_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("inbox");
        let raw = root.join("AJL.raw");
        if !raw.is_file() || find_thermo_parser().is_none() {
            eprintln!("skipped: needs inbox/AJL.raw and ThermoRawFileParser");
            return;
        }
        let out = std::env::temp_dir().join("chromalens-test-convert");
        let _ = std::fs::create_dir_all(&out);
        let mzml = convert_raw(&raw, &out).expect("conversion should succeed");
        let scans = crate::mzml::load_mzml(&mzml).expect("the mzML should be readable");
        assert!(scans.len() > 100, "expected many scans, got {}", scans.len());
    }

    #[test]
    fn only_msconvert_itself_is_accepted_as_the_converter() {
        let tmp = std::env::temp_dir().join("chromalens-test-fake-program.exe");
        std::fs::write(&tmp, b"x").unwrap();
        assert!(save_msconvert(&tmp).is_err(), "a program that is not msconvert must be refused");
        let _ = std::fs::remove_file(&tmp);
        assert!(!is_msconvert_file(Path::new("C:/FragPipe/FragPipe-24.0.exe")));
    }

    #[test]
    fn the_default_save_folder_is_named_for_the_app() {
        assert!(default_output_folder().ends_with("Chromalens converted"));
    }

    #[test]
    fn a_writable_folder_passes_the_check() {
        let dir = std::env::temp_dir().join("chromalens-test-writable");
        assert!(check_writable(&dir).is_ok());
    }
}
