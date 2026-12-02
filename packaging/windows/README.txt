CHROMALENS GC-MS
================

A viewer for GC-MS runs: chromatograms, peak integration, mass spectra,
marked spots, and Excel figures.

INSTALL (RECOMMENDED)
--------------------
1. Unzip this whole folder anywhere (for example your Desktop).
2. Double-click "Install Chromalens.bat".
3. It copies Chromalens GC-MS and its mzML converter (ThermoRawFileParser)
   to your user folder, adds Desktop and Start menu shortcuts, and tells
   Chromalens where the converter is. No administrator rights are needed.
4. Open "Chromalens GC-MS" from the Desktop or the Start menu.

To remove it, double-click "uninstall.ps1" with PowerShell (right-click,
"Run with PowerShell"). Your settings and converted files are kept.

RUN WITHOUT INSTALLING
----------------------
1. Unzip this folder anywhere.
2. Double-click "Chromalens GC-MS.exe".
3. Windows may say "Windows protected your PC" the first time. Click
   "More info", then "Run anyway". This happens because the program is not
   signed by a publisher.

FIRST STEPS
-----------
A short tutorial opens when the program starts. The "Tutorial" button in the
top bar opens it again.

  - Drop a data folder (or a .D run) onto the window, or press
    "Choose data folder".
  - Tick a run's checkbox to show its chromatogram and mass spectrum.
  - Click the chromatogram to choose a time point. Press M to mark a spot.
  - "Export figure to Excel" writes a figure with every marked spot.
  - Ctrl+Z (Cmd+Z on a Mac) undoes the last change.

The file "chromalens.ico" is the program icon, in case you want it for a
shortcut.

RAW FILES
---------
Thermo Orbitrap .raw files are converted to mzML automatically, using the
ThermoRawFileParser folder included here. No other program is needed.

