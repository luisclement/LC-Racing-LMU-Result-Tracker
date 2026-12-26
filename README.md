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

## v4.5 Highlights
- **Automatic Community Tagging for Other Human Drivers:** Any human driver who does not match **My Name** (default `Luis Clement`) is automatically tagged as `Community`, alongside `<Dedicated>1</Dedicated>`, `<Setting>Multiplayer</Setting>`, and named server sessions. Every driver keeps their own row so lobby opponents never overwrite your PBs.
- **Race & Qualy Finishing Positions (`Pos` column):** Reads `<Position>`, `<ClassPosition>`, `<GridPos>`, `<ClassGridPos>`, and `<FinishStatus>` for every driver. Shows overall and class finish (e.g., `P12 (C3)`) with podium color coding, sortable header, full race-by-race finish history on hover, and CSV export.

## v4.6 Highlights
- **All Sessions (History) vs. Personal Bests View:** Switch between **Personal Bests** (grouped by Track/Car/Session/Driver) and **All Sessions (History)** so every single race—even when slower than your all-time PB—appears immediately as its own row sorted by `Date / Time`.
- **Bulletproof Online XML Parser:** Sanitizes stray `&` characters and non-UTF-8 bytes in online server/driver/chat tags so `quick-xml` never aborts before reaching your `<Driver>` block, and preserves Race results even when no valid lap time was set (e.g., DNF / Lap 1 incident).

## v4.7 Highlights
- **Qualy & Race Fuel Column (`Fuel`):** Reads per-lap `fuel` and `fuelUsed` attributes from LMU XML `<Lap>` tags. Displays **Start fuel** for Qualifying/Practice/Training (e.g., `18%`) and **Start → End fuel** for Races (e.g., `62%→8%`, highlighted red if finishing ≤ 5%), with full 1-decimal Start / End / Net Used breakdown on hover and `Fuel Start` / `Fuel End` columns in CSV exports.
