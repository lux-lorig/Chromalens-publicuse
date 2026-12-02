# Chromalens GC-MS

A desktop viewer for GC-MS and mass spectrometry runs. It shows the chromatogram, integrates peaks (area and area %), shows each peak's mass spectrum with its ion abundances, marks spots, and exports to Excel and CSV. It runs on Windows and macOS.

## What it reads

- **Agilent MassHunter `.D` run folders**, read directly.
- **mzML** files.
- **Thermo `.raw` files** (Orbitrap), converted to mzML first with ThermoRawFileParser (included in the packaged builds) or ProteoWizard `msconvert`.

## Features

- Chromatogram with overlaid runs, zoom and pan, and a time cursor.
- Peak integration with trapezoid area and area % for each peak. Add or remove peaks by hand.
- Mass spectrum of the ticked runs, with a table of each mass's abundance.
- Marked spots, exported with their spectra to one Excel figure.
- Excel (.xlsx) and CSV export.
- Mass spec / Orbitrap mode with a formula predictor (ion m/z and isotope pattern).
- Batch conversion of RAW files to mzML, with progress and Stop.
- Any panel can be hidden and shown again from the View menu.
- Two looks: Calm (default) and Hyperpop.

## Build and run from source

1. Install Rust from [rustup.rs](https://rustup.rs).
2. On Windows, install the Visual Studio Build Tools with the "Desktop development with C++" workload.
3. In this folder:

```
cargo run --release
```

Run the tests with `cargo test`.

## Packaging

- **Windows:** `powershell -ExecutionPolicy Bypass -File packaging\windows\package.ps1` builds `dist\Chromalens-GC-MS-Windows.zip`. The zip includes ThermoRawFileParser, downloaded from its official release when it is not already present. `install.ps1` in the zip installs the program for the current user.
- **macOS:** `bash packaging/macos/build_mac_app.sh` builds `dist/Chromalens GC-MS.app`, with ThermoRawFileParser for Apple Silicon and Intel.
- **GitHub Actions:** `.github/workflows/build.yml` builds both platforms on every push and uploads the zips as artifacts. Pushing a tag such as `v1.0.0` also publishes them as a GitHub Release.

ThermoRawFileParser is maintained by CompOmics at [github.com/CompOmics/ThermoRawFileParser](https://github.com/CompOmics/ThermoRawFileParser). It is not stored in this repository.

## Settings

The program remembers its settings in `%APPDATA%\Chromalens GC-MS` on Windows, `~/Library/Application Support/Chromalens GC-MS` on macOS, and `~/.config/Chromalens GC-MS` elsewhere. They hold the converter locations, the save folder, the look and the tutorial state.

## License

No license has been chosen yet.
