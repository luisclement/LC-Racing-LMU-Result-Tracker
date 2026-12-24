# LC Racing - LMU Result Tracker

A lightweight, native Rust desktop utility for **Le Mans Ultimate** that scans `UserData\Log\Results` XML logs and displays your all-time personal bests across **Trainings**, **Race Weekends** (Practice, Qualy, Warmup, Race), and online events.

## Features
- **Training & Race Weekend Support:** Parses `<TestDay>`, `<Practice1..4>`, `<Qualify>`, `<Warmup>`, and `<Race>` XML blocks directly. Includes a **Session** dropdown filter (`All Sessions`, `Training / Practice`, `Qualy`, `Race`, `Warmup`) and a **Split by Session** toggle.
- **Editable Driver Column:** Click any **Driver ✎** cell in the table to manually assign or override who drove that session/combo. Overrides are saved automatically to `%APPDATA%\lmu-pb\driver_overrides.txt` and included in CSV exports.
- **Community Reference Comparison:** Built-in benchmark reference times per track & class (Hypercar, LMP2, LMGT3, GTE) with color-coded delta (`vs Ref`) and hover percentage.
- **Purple Overall Track Sectors (Toggle):** Highlights your fastest S1, S2, and S3 across *all* cars on a given track in purple.
- **Modern Dark Motorsport UI:** KPI summary cards, color-coded class & session badges, Track/Session/Source/Class/Driver/Search filters, live `● LIVE WATCH` auto-refresh, and CSV export.

## Build & Run (Windows)
Double-click `build_and_run.bat` to run tests, embed the LC-Racing icon, compile `target\release\lmu-pb.exe`, and launch.
