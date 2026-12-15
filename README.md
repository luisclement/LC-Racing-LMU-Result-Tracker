# LC Racing - LMU Result Tracker

A lightweight, native Rust desktop utility for **Le Mans Ultimate** that scans `UserData\Log\Results` XML logs and displays your all-time personal bests per Track and Car.

## Features
- **Community Reference Comparison:** Built-in benchmark reference times per track & class (Hypercar, LMP2, LMGT3, GTE) with color-coded delta (`vs Ref`) and hover percentage.
- **Purple Overall Track Sectors (Toggle):** Highlights your fastest S1, S2, and S3 across *all* cars on a given track in purple.
- **Track, Class & Search Filters:** Dedicated Track dropdown, Class dropdown, and live text filter.
- **Modern Dark Motorsport UI:** KPI summary cards, color-coded class badges, monospace telemetry alignment, and a live `● LIVE WATCH` status pill.
- **Auto-Watching & CSV Export:** Automatically refreshes when a new LMU session finishes and exports filtered tables (including Ref Time and Delta) to CSV.

## Build & Run (Windows)
Double-click `build_and_run.bat` to run tests, embed the LC-Racing icon, compile `target\release\lmu-pb.exe`, and launch.
