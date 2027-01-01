# LCRacing LMU Result Tracker

A lightweight, native Rust desktop utility for **Le Mans Ultimate** that scans `UserData\Log\Results` XML logs and displays your all-time personal bests across **Trainings**, **Race Weekends** (Practice, Qualy, Warmup, Race), and online events.

## Features
- **Training & Race Weekend Support:** Parses `<TestDay>`, `<Practice1..4>`, `<Qualify>`, `<Warmup>`, and `<Race>` XML blocks directly. Includes a **Session** dropdown filter (`All Sessions`, `Training / Practice`, `Qualy`, `Race`, `Warmup`) and a **Split by Session** toggle.
- **Editable Driver Column:** Click any **Driver ✎** cell in the table to manually assign or override who drove that session/combo. Overrides are saved automatically to `%APPDATA%\lmu-pb\driver_overrides.txt` and included in CSV exports.
- **Community Reference Comparison:** Built-in benchmark reference times per track & class (Hypercar, LMP2, LMGT3, GTE) with color-coded delta (`vs Ref`) and hover percentage.
- **Purple Overall Track Sectors (Toggle):** Highlights your fastest S1, S2, and S3 across *all* cars on a given track in purple.
- **The same window as the other LC-Racing apps:** state on top, pages with icons on the left (Personal bests, All sessions, Results folder, Live capture, Columns, Settings), your own colour and text size, filters, new results added by themselves, and CSV export.

## Build & Run (Windows)
Double-click `build_and_run.bat` to run tests, compile `target\release\lmu-pb.exe`, and launch.

Double-click `build_setup.bat` to make the setup program in `dist` (needs Inno Setup). It asks whether you want a shortcut on the desktop.

The icon (`assets\app.ico`) is the purple `LC-SIM.ico`, and the menu's drawings (`src\icons.rs`) come from `Shared style\icons.py`, both next to this folder.

## v5.0.1
- New name, LCRacing LMU Result Tracker, with the purple LC SIM icon. Your settings and driver names stay.

## v5.0
- New window in the shared LC-Racing style, with its own icon and a setup program. Your settings and driver names stay.

## v4.5 Highlights
- **Automatic Community Tagging for Other Human Drivers:** Any human driver who does not match **My Name** (default `Luis Clement`) is automatically tagged as `Community`, alongside `<Dedicated>1</Dedicated>`, `<Setting>Multiplayer</Setting>`, and named server sessions. Every driver keeps their own row so lobby opponents never overwrite your PBs.
- **Race & Qualy Finishing Positions (`Pos` column):** Reads `<Position>`, `<ClassPosition>`, `<GridPos>`, `<ClassGridPos>`, and `<FinishStatus>` for every driver. Shows overall and class finish (e.g., `P12 (C3)`) with podium color coding, sortable header, full race-by-race finish history on hover, and CSV export.

## v4.6 Highlights
- **All Sessions (History) vs. Personal Bests View:** Switch between **Personal Bests** (grouped by Track/Car/Session/Driver) and **All Sessions (History)** so every single race—even when slower than your all-time PB—appears immediately as its own row sorted by `Date / Time`.
- **Bulletproof Online XML Parser:** Sanitizes stray `&` characters and non-UTF-8 bytes in online server/driver/chat tags so `quick-xml` never aborts before reaching your `<Driver>` block, and preserves Race results even when no valid lap time was set (e.g., DNF / Lap 1 incident).

## v4.7 Highlights
- **Qualy & Race Fuel Column (`Fuel`):** Reads per-lap `fuel` and `fuelUsed` attributes from LMU XML `<Lap>` tags. Displays **Start fuel** for Qualifying/Practice/Training (e.g., `18%`) and **Start → End fuel** for Races (e.g., `62%→8%`, highlighted red if finishing ≤ 5%), with full 1-decimal Start / End / Net Used breakdown on hover and `Fuel Start` / `Fuel End` columns in CSV exports.

## v4.8 Highlights
- **Virtual Energy (`VE`) Column for Hypercar & LMGT3:** Parses per-lap `ve` and `veUsed` attributes from LMU XML `<Lap>` tags. Displays **Start VE** for Qualifying/Practice/Training and **Start → End VE** for Races (in purple, or red if finishing ≤ 5%), with 1-decimal Start / End / Net Used tooltips, race-by-race VE in the `Pos` hover history, and `VE Start` / `VE End` columns in CSV exports.

## v4.9 Highlights
- **Built-In Live Capture Toggle (LMU Local REST API):** Lightweight background poller (`127.0.0.1:6397`, zero plugins required) with a direct **Live Capture (LMU API)** toggle and status badge. Automatically records Start/End Fuel and VE during online Community races into `%APPDATA%\lmu-pb\live_resources.txt` and merges them into your XML results.
- **Ideal Fuel Ratio Column (`Fuel Ratio`):** Calculates the recommended pit-menu **Fuel/VE Ratio** (+2% race safety margin) for Hypercar & LMGT3 stints—plus projected full-stint fuel tank % on hover—and **Fuel per Lap** for LMP2/GTE classes. Sortable and included in CSV exports.
- **Column Visibility Dropdown (`Columns ▾`):** Show or hide any table column on the fly, switch to **Race Compact** or **Show All**, and persist your layout across restarts.
