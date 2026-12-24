#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use egui_extras::{Column, TableBuilder};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use quick_xml::events::Event as XmlEvent;
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

// --- Color Palette (Modern Dark Motorsport Telemetry Theme) ---
const BG_APP: egui::Color32 = egui::Color32::from_rgb(13, 17, 23);
const BG_PANEL: egui::Color32 = egui::Color32::from_rgb(20, 25, 34);
const BG_CARD: egui::Color32 = egui::Color32::from_rgb(26, 33, 45);
const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(44, 54, 72);
const ACCENT_CYAN: egui::Color32 = egui::Color32::from_rgb(56, 189, 248);
const ACCENT_GREEN: egui::Color32 = egui::Color32::from_rgb(74, 222, 128);
const ACCENT_PURPLE: egui::Color32 = egui::Color32::from_rgb(198, 120, 255);
const ACCENT_AMBER: egui::Color32 = egui::Color32::from_rgb(251, 191, 36);
const ACCENT_RED: egui::Color32 = egui::Color32::from_rgb(248, 113, 113);
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(148, 163, 184);

#[derive(Clone, Debug)]
struct SessionRecord {
    track: String,
    car: String,
    car_class: String,
    driver_name: String,
    best_lap_sec: f64,
    best_s1: Option<f64>,
    best_s2: Option<f64>,
    best_s3: Option<f64>,
    session_type: String,
    is_community: bool,
    server_name: String,
    date: String,
}

#[derive(Clone, Debug)]
struct PersonalBest {
    row_key: String,
    track: String,
    car: String,
    car_class: String,
    driver_name: String,
    best_lap_sec: f64,
    best_s1: Option<f64>,
    best_s2: Option<f64>,
    best_s3: Option<f64>,
    session_type: String,
    is_community: bool,
    server_name: String,
    date: String,
    sessions_count: u32,
}

impl PersonalBest {
    fn theoretical_best(&self) -> Option<f64> {
        match (self.best_s1, self.best_s2, self.best_s3) {
            (Some(s1), Some(s2), Some(s3)) => Some(s1 + s2 + s3),
            _ => None,
        }
    }

    fn ref_time(&self) -> Option<f64> {
        community_ref_time(&self.track, &self.car_class)
    }

    fn ref_delta(&self) -> Option<f64> {
        self.ref_time().map(|r| self.best_lap_sec - r)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortColumn {
    Track,
    Driver,
    BestLap,
    Delta,
    Source,
    Date,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct AppConfig {
    results_dir: Option<String>,
    driver_name: Option<String>,
    purple_overall_sectors: Option<bool>,
    split_by_session: Option<bool>,
}

fn config_dir() -> PathBuf {
    if let Ok(appdata) = env::var("APPDATA") {
        PathBuf::from(appdata).join("lmu-pb")
    } else if let Ok(home) = env::var("HOME") {
        PathBuf::from(home).join(".config").join("lmu-pb")
    } else {
        PathBuf::from(".")
    }
}

fn config_path() -> PathBuf {
    config_dir().join("config.txt")
}

fn overrides_path() -> PathBuf {
    config_dir().join("driver_overrides.txt")
}

fn load_config_from(path: &Path) -> AppConfig {
    let mut cfg = AppConfig::default();
    if let Ok(content) = fs::read_to_string(path) {
        for line in content.lines() {
            if let Some((key, val)) = line.split_once('=') {
                let val = val.trim().to_string();
                match key.trim() {
                    "results_dir" if !val.is_empty() => cfg.results_dir = Some(val),
                    "driver_name" => cfg.driver_name = Some(val),
                    "purple_overall_sectors" => {
                        cfg.purple_overall_sectors = Some(val == "true" || val == "1");
                    }
                    "split_by_session" => {
                        cfg.split_by_session = Some(val == "true" || val == "1");
                    }
                    _ => {}
                }
            }
        }
    }
    cfg
}

fn save_config_to(
    path: &Path,
    results_dir: &str,
    driver_name: &str,
    purple_overall: bool,
    split_by_session: bool,
) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let content = format!(
        "results_dir={}\ndriver_name={}\npurple_overall_sectors={}\nsplit_by_session={}\n",
        results_dir.trim(),
        driver_name.trim(),
        purple_overall,
        split_by_session
    );
    let _ = fs::write(path, content);
}

fn load_driver_overrides_from(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(content) = fs::read_to_string(path) {
        for line in content.lines() {
            if let Some((k, v)) = line.split_once('\t') {
                if !k.is_empty() && !v.is_empty() {
                    map.insert(k.to_string(), v.to_string());
                }
            }
        }
    }
    map
}

fn save_driver_overrides_to(path: &Path, overrides: &HashMap<String, String>) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut lines: Vec<String> = overrides
        .iter()
        .filter(|(k, v)| !k.is_empty() && !v.trim().is_empty())
        .map(|(k, v)| {
            let clean_v = v.replace(['\t', '\r', '\n'], " ");
            format!("{}\t{}", k, clean_v)
        })
        .collect();
    lines.sort();
    let _ = fs::write(path, lines.join("\n"));
}

/// Built-in community reference lap times (seconds) for LMU tracks & classes.
/// Represents competitive top-split / esports benchmark pace.
fn community_ref_time(track: &str, car_class: &str) -> Option<f64> {
    let t = track.to_lowercase();
    let c = car_class.to_lowercase();

    let class_key = if c.contains("hyp") {
        "hyp"
    } else if c.contains("lmp2") {
        "lmp2"
    } else if c.contains("gt3") {
        "gt3"
    } else if c.contains("gte") {
        "gte"
    } else {
        return None;
    };

    // (track_keyword, hyp_sec, lmp2_sec, gt3_sec, gte_sec)
    let table: &[(&str, f64, f64, f64, f64)] = &[
        ("sarthe", 204.5, 214.0, 234.5, 230.0),
        ("le mans", 204.5, 214.0, 234.5, 230.0),
        ("spa", 121.5, 128.5, 138.0, 135.5),
        ("monza", 95.5, 100.5, 107.5, 106.0),
        ("sebring", 105.5, 111.0, 120.5, 118.5),
        ("portimao", 90.5, 95.0, 102.5, 101.0),
        ("algarve", 90.5, 95.0, 102.5, 101.0),
        ("fuji", 88.5, 93.0, 100.5, 98.5),
        ("bahrain", 107.0, 113.0, 121.5, 119.5),
        ("imola", 90.5, 95.5, 102.0, 100.5),
        ("interlagos", 83.0, 87.5, 94.5, 93.0),
        ("sao paulo", 83.0, 87.5, 94.5, 93.0),
        ("americas", 111.5, 117.5, 126.0, 124.0),
        ("cota", 111.5, 117.5, 126.0, 124.0),
        ("lusail", 100.0, 105.5, 114.5, 112.5),
        ("qatar", 100.0, 105.5, 114.5, 112.5),
        ("silverstone", 100.5, 106.0, 117.5, 115.5),
        ("paul ricard", 101.0, 106.5, 115.0, 113.5),
    ];

    for &(kw, hyp, lmp2, gt3, gte) in table {
        if t.contains(kw) {
            return Some(match class_key {
                "hyp" => hyp,
                "lmp2" => lmp2,
                "gt3" => gt3,
                "gte" => gte,
                _ => return None,
            });
        }
    }
    None
}

fn update_min(slot: &mut Option<f64>, candidate: Option<f64>) {
    if let Some(c) = candidate {
        if c > 1.0 {
            *slot = Some(match *slot {
                Some(existing) => existing.min(c),
                None => c,
            });
        }
    }
}

fn is_best_match(val: Option<f64>, best: Option<f64>) -> bool {
    match (val, best) {
        (Some(v), Some(b)) => (v - b).abs() < 1e-4,
        _ => false,
    }
}

fn session_matches_filter(session_type: &str, filter: &str) -> bool {
    match filter {
        "All Sessions" => true,
        "Training / Practice" => session_type == "Training" || session_type == "Practice",
        other => session_type == other,
    }
}

fn source_matches_filter(is_community: bool, filter: &str) -> bool {
    match filter {
        "Community" => is_community,
        "Local" => !is_community,
        _ => true,
    }
}

fn source_label(is_community: bool) -> &'static str {
    if is_community {
        "Community"
    } else {
        "Local"
    }
}

fn session_type_from_tag(tag: &str) -> Option<&'static str> {
    match tag {
        "TestDay" => Some("Training"),
        "Practice1" | "Practice2" | "Practice3" | "Practice4" => Some("Practice"),
        "Qualify" => Some("Qualy"),
        "Warmup" => Some("Warmup"),
        "Race" => Some("Race"),
        _ => None,
    }
}

fn extract_date_time_from_filename(filename: &str) -> String {
    // LMU filenames typically start with YYYY_MM_DD_HH_MM_SS...
    if filename.is_ascii() && filename.len() >= 16 {
        let bytes = filename.as_bytes();
        if bytes[4] == b'_' && bytes[7] == b'_' && bytes[10] == b'_' && bytes[13] == b'_' {
            let date_part = filename[0..10].replace('_', "-");
            let hour = &filename[11..13];
            let min = &filename[14..16];
            if hour.chars().all(|c| c.is_ascii_digit()) && min.chars().all(|c| c.is_ascii_digit()) {
                return format!("{} {}:{}", date_part, hour, min);
            }
        }
    }
    filename.get(0..10).unwrap_or("Unknown").replace('_', "-")
}

fn normalize_time_string(raw: &str) -> Option<String> {
    // XML <TimeString> is typically "YYYY/MM/DD HH:MM:SS"
    let trimmed = raw.trim();
    if trimmed.is_ascii() && trimmed.len() >= 16 {
        let date_part = trimmed[0..10].replace('/', "-");
        let time_part = &trimmed[11..16];
        if time_part.as_bytes().get(2) == Some(&b':') {
            return Some(format!("{} {}", date_part, time_part));
        }
    }
    None
}

fn session_type_from_filename(filename: &str) -> &'static str {
    let upper = filename.to_uppercase();
    if upper.contains("R1.") || upper.contains("R2.") || upper.contains("R.") || upper.ends_with("R.XML") {
        "Race"
    } else if upper.contains("Q1.") || upper.contains("Q2.") || upper.contains("Q.") || upper.ends_with("Q.XML") {
        "Qualy"
    } else if upper.contains("WU.") || upper.contains("W.") {
        "Warmup"
    } else if upper.contains("TD.") || upper.contains("TEST") {
        "Training"
    } else {
        "Practice"
    }
}

fn collect_driver_options(
    records: &[PersonalBest],
    overrides: &HashMap<String, String>,
) -> Vec<String> {
    let mut driver_set: Vec<String> = records
        .iter()
        .map(|r| {
            overrides
                .get(&r.row_key)
                .map(|s| s.as_str())
                .unwrap_or(r.driver_name.as_str())
                .trim()
                .to_string()
        })
        .filter(|d| !d.is_empty())
        .collect();
    driver_set.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b)));
    driver_set.dedup();
    std::iter::once("All Drivers".to_string())
        .chain(driver_set)
        .collect()
}

struct LmuPbApp {
    results_dir: String,
    driver_name: String,
    search_filter: String,
    track_filter: String,
    session_filter: String,
    source_filter: String,
    class_filter: String,
    driver_filter: String,
    purple_overall_sectors: bool,
    split_by_session: bool,
    sort_col: SortColumn,
    sort_asc: bool,
    files_parsed: usize,
    raw_sessions: Vec<SessionRecord>,
    records: Vec<PersonalBest>,
    driver_overrides: HashMap<String, String>,
    tracks: Vec<String>,
    classes: Vec<String>,
    drivers: Vec<String>,
    track_overall_sectors: HashMap<String, (Option<f64>, Option<f64>, Option<f64>)>,
    status: String,
    watching: bool,
    watcher: Option<RecommendedWatcher>,
    fs_rx: Option<Receiver<()>>,
    pending_rescan: Option<Instant>,
}

impl LmuPbApp {
    fn new(ctx: egui::Context) -> Self {
        apply_modern_theme(&ctx);

        let default_path =
            r"C:\Program Files (x86)\Steam\steamapps\common\Le Mans Ultimate\UserData\Log\Results";
        let cfg = load_config_from(&config_path());
        let driver_overrides = load_driver_overrides_from(&overrides_path());

        let results_dir = cfg.results_dir.unwrap_or_else(|| default_path.to_string());
        let driver_name = cfg.driver_name.unwrap_or_default();
        let purple_overall_sectors = cfg.purple_overall_sectors.unwrap_or(true);
        let split_by_session = cfg.split_by_session.unwrap_or(true);

        let mut app = Self {
            results_dir,
            driver_name,
            search_filter: String::new(),
            track_filter: "All Tracks".to_string(),
            session_filter: "All Sessions".to_string(),
            source_filter: "All Sources".to_string(),
            class_filter: "All".to_string(),
            driver_filter: "All Drivers".to_string(),
            purple_overall_sectors,
            split_by_session,
            sort_col: SortColumn::Track,
            sort_asc: true,
            files_parsed: 0,
            raw_sessions: Vec::new(),
            records: Vec::new(),
            driver_overrides,
            tracks: vec!["All Tracks".to_string()],
            classes: vec!["All".to_string()],
            drivers: vec!["All Drivers".to_string()],
            track_overall_sectors: HashMap::new(),
            status: "Enter your driver name (or leave blank for all player logs) and click Scan."
                .to_string(),
            watching: false,
            watcher: None,
            fs_rx: None,
            pending_rescan: None,
        };
        if Path::new(&app.results_dir).exists() {
            app.scan_logs();
            app.start_watching(ctx);
        }
        app
    }

    fn save_config(&self) {
        save_config_to(
            &config_path(),
            &self.results_dir,
            &self.driver_name,
            self.purple_overall_sectors,
            self.split_by_session,
        );
    }

    fn save_driver_overrides(&self) {
        save_driver_overrides_to(&overrides_path(), &self.driver_overrides);
    }

    fn effective_driver<'a>(&'a self, rec: &'a PersonalBest) -> &'a str {
        self.driver_overrides
            .get(&rec.row_key)
            .map(|s| s.as_str())
            .unwrap_or(rec.driver_name.as_str())
    }

    fn start_watching(&mut self, ctx: egui::Context) {
        self.watcher = None;
        self.fs_rx = None;
        self.watching = false;

        let dir = Path::new(&self.results_dir);
        if !dir.exists() {
            return;
        }

        let (tx, rx) = mpsc::channel::<()>();
        let watcher_res = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(event) = res {
                let is_write = matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_));
                let is_xml = event
                    .paths
                    .iter()
                    .any(|p| p.extension().and_then(|e| e.to_str()) == Some("xml"));
                if is_write && is_xml {
                    let _ = tx.send(());
                    ctx.request_repaint();
                }
            }
        });

        if let Ok(mut watcher) = watcher_res {
            if watcher.watch(dir, RecursiveMode::NonRecursive).is_ok() {
                self.watcher = Some(watcher);
                self.fs_rx = Some(rx);
                self.watching = true;
            }
        }
    }

    fn scan_logs(&mut self) {
        let dir = Path::new(&self.results_dir);
        if !dir.exists() {
            self.status = "Results folder not found. Use Browse to select it.".to_string();
            return;
        }

        let target_driver = self.driver_name.trim().to_lowercase();
        let mut all_sessions: Vec<SessionRecord> = Vec::new();
        let mut files_parsed = 0;

        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("xml") {
                    if let Some(parsed) = parse_xml_file(&path, &target_driver) {
                        files_parsed += 1;
                        all_sessions.extend(parsed);
                    }
                }
            }
        }

        self.files_parsed = files_parsed;
        self.raw_sessions = all_sessions;
        self.rebuild_records();
    }

    fn rebuild_records(&mut self) {
        let mut bests: HashMap<String, PersonalBest> = HashMap::new();

        for s in &self.raw_sessions {
            if !session_matches_filter(&s.session_type, &self.session_filter) {
                continue;
            }
            if !source_matches_filter(s.is_community, &self.source_filter) {
                continue;
            }

            let row_key = if self.split_by_session {
                format!("{}|{}|{}", s.track, s.car, s.session_type)
            } else {
                format!("{}|{}", s.track, s.car)
            };

            bests
                .entry(row_key.clone())
                .and_modify(|existing| {
                    existing.sessions_count += 1;
                    if s.best_lap_sec < existing.best_lap_sec {
                        existing.best_lap_sec = s.best_lap_sec;
                        existing.session_type = s.session_type.clone();
                        existing.is_community = s.is_community;
                        existing.server_name = s.server_name.clone();
                        existing.date = s.date.clone();
                        existing.driver_name = s.driver_name.clone();
                    }
                    update_min(&mut existing.best_s1, s.best_s1);
                    update_min(&mut existing.best_s2, s.best_s2);
                    update_min(&mut existing.best_s3, s.best_s3);
                })
                .or_insert_with(|| PersonalBest {
                    row_key,
                    track: s.track.clone(),
                    car: s.car.clone(),
                    car_class: s.car_class.clone(),
                    driver_name: s.driver_name.clone(),
                    best_lap_sec: s.best_lap_sec,
                    best_s1: s.best_s1,
                    best_s2: s.best_s2,
                    best_s3: s.best_s3,
                    session_type: s.session_type.clone(),
                    is_community: s.is_community,
                    server_name: s.server_name.clone(),
                    date: s.date.clone(),
                    sessions_count: 1,
                });
        }

        let list: Vec<PersonalBest> = bests.into_values().collect();

        // Compute overall best S1/S2/S3 per track (independent of car used)
        let mut track_sectors: HashMap<String, (Option<f64>, Option<f64>, Option<f64>)> =
            HashMap::new();
        for r in &list {
            let entry = track_sectors
                .entry(r.track.clone())
                .or_insert((None, None, None));
            update_min(&mut entry.0, r.best_s1);
            update_min(&mut entry.1, r.best_s2);
            update_min(&mut entry.2, r.best_s3);
        }
        self.track_overall_sectors = track_sectors;

        // Populate unique tracks dropdown from all raw sessions so filter choices stay stable
        let mut track_set: Vec<String> = self
            .raw_sessions
            .iter()
            .map(|r| r.track.clone())
            .filter(|t| !t.is_empty())
            .collect();
        track_set.sort();
        track_set.dedup();
        self.tracks = std::iter::once("All Tracks".to_string())
            .chain(track_set)
            .collect();
        if !self.tracks.contains(&self.track_filter) {
            self.track_filter = "All Tracks".to_string();
        }

        // Populate unique classes dropdown
        let mut class_set: Vec<String> = self
            .raw_sessions
            .iter()
            .map(|r| r.car_class.clone())
            .filter(|c| !c.is_empty())
            .collect();
        class_set.sort();
        class_set.dedup();
        self.classes = std::iter::once("All".to_string()).chain(class_set).collect();
        if !self.classes.contains(&self.class_filter) {
            self.class_filter = "All".to_string();
        }

        self.status = format!(
            "Scanned {} XML logs ({} sessions)  •  {} rows shown  •  Tip: click any Driver cell to edit/assign manually",
            self.files_parsed,
            self.raw_sessions.len(),
            list.len()
        );
        self.records = list;
        self.refresh_driver_options(true);
        self.sort_records();
    }

    fn refresh_driver_options(&mut self, reset_if_missing: bool) {
        self.drivers = collect_driver_options(&self.records, &self.driver_overrides);
        if reset_if_missing && !self.drivers.contains(&self.driver_filter) {
            self.driver_filter = "All Drivers".to_string();
        }
    }

    fn toggle_sort(&mut self, col: SortColumn) {
        if self.sort_col == col {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort_col = col;
            self.sort_asc = col != SortColumn::Date;
        }
        self.sort_records();
    }

    fn sort_records(&mut self) {
        let asc = self.sort_asc;
        let overrides = &self.driver_overrides;
        match self.sort_col {
            SortColumn::Track => {
                self.records.sort_by(|a, b| {
                    let ord = a
                        .track
                        .cmp(&b.track)
                        .then(a.best_lap_sec.total_cmp(&b.best_lap_sec));
                    if asc { ord } else { ord.reverse() }
                });
            }
            SortColumn::Driver => {
                self.records.sort_by(|a, b| {
                    let da = overrides
                        .get(&a.row_key)
                        .map(|s| s.as_str())
                        .unwrap_or(a.driver_name.as_str());
                    let db = overrides
                        .get(&b.row_key)
                        .map(|s| s.as_str())
                        .unwrap_or(b.driver_name.as_str());
                    let ord = da
                        .to_lowercase()
                        .cmp(&db.to_lowercase())
                        .then(a.track.cmp(&b.track));
                    if asc { ord } else { ord.reverse() }
                });
            }
            SortColumn::BestLap => {
                self.records.sort_by(|a, b| {
                    let ord = a
                        .best_lap_sec
                        .total_cmp(&b.best_lap_sec)
                        .then(a.track.cmp(&b.track));
                    if asc { ord } else { ord.reverse() }
                });
            }
            SortColumn::Delta => {
                self.records.sort_by(|a, b| {
                    let da = a.ref_delta().unwrap_or(f64::INFINITY);
                    let db = b.ref_delta().unwrap_or(f64::INFINITY);
                    let ord = da.total_cmp(&db).then(a.track.cmp(&b.track));
                    if asc { ord } else { ord.reverse() }
                });
            }
            SortColumn::Source => {
                self.records.sort_by(|a, b| {
                    let ord = b
                        .is_community
                        .cmp(&a.is_community)
                        .then(a.track.cmp(&b.track))
                        .then(a.best_lap_sec.total_cmp(&b.best_lap_sec));
                    if asc { ord } else { ord.reverse() }
                });
            }
            SortColumn::Date => {
                self.records.sort_by(|a, b| {
                    let ord = a.date.cmp(&b.date).then(a.track.cmp(&b.track));
                    if asc { ord } else { ord.reverse() }
                });
            }
        }
    }

    fn filtered_records(&self) -> Vec<&PersonalBest> {
        let filter = self.search_filter.to_lowercase();
        self.records
            .iter()
            .filter(|r| {
                let drv = self.effective_driver(r);
                (self.track_filter == "All Tracks" || r.track == self.track_filter)
                    && (self.class_filter == "All" || r.car_class == self.class_filter)
                    && (self.driver_filter == "All Drivers" || drv.trim() == self.driver_filter)
                    && (filter.is_empty()
                        || r.track.to_lowercase().contains(&filter)
                        || r.car.to_lowercase().contains(&filter)
                        || drv.to_lowercase().contains(&filter))
            })
            .collect()
    }

    fn export_csv(&mut self) {
        let rows = self.filtered_records();
        if rows.is_empty() {
            self.status = "Nothing to export.".to_string();
            return;
        }

        if let Some(path) = rfd::FileDialog::new()
            .add_filter("CSV", &["csv"])
            .set_file_name("lmu_personal_bests.csv")
            .save_file()
        {
            let mut out = String::from(
                "Track,Car,Class,Driver,Best Lap,Ref Time,Delta (s),Theoretical,Best S1,Best S2,Best S3,Session,Source,Date / Time,Runs\n",
            );
            for rec in &rows {
                let drv = self.effective_driver(rec);
                let ref_str = rec.ref_time().map(format_lap_time).unwrap_or_default();
                let delta_str = rec
                    .ref_delta()
                    .map(|d| format!("{:+.3}", d))
                    .unwrap_or_default();
                let theo = rec
                    .theoretical_best()
                    .map(format_lap_time)
                    .unwrap_or_default();
                let line = format!(
                    "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                    escape_csv(&rec.track),
                    escape_csv(&rec.car),
                    escape_csv(&rec.car_class),
                    escape_csv(drv),
                    format_lap_time(rec.best_lap_sec),
                    ref_str,
                    delta_str,
                    theo,
                    format_sector_csv(rec.best_s1),
                    format_sector_csv(rec.best_s2),
                    format_sector_csv(rec.best_s3),
                    escape_csv(&rec.session_type),
                    source_label(rec.is_community),
                    escape_csv(&rec.date),
                    rec.sessions_count
                );
                out.push_str(&line);
            }

            match fs::write(&path, out) {
                Ok(_) => {
                    self.status = format!("Exported {} rows to {}", rows.len(), path.display());
                }
                Err(e) => {
                    self.status = format!("CSV export failed: {}", e);
                }
            }
        }
    }
}

fn apply_modern_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_APP;
    visuals.panel_fill = BG_APP;
    visuals.faint_bg_color = egui::Color32::from_rgb(18, 23, 31);
    visuals.extreme_bg_color = egui::Color32::from_rgb(10, 13, 18);
    visuals.selection.bg_fill = egui::Color32::from_rgb(30, 64, 110);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT_CYAN);

    let r = egui::Rounding::same(6.0_f32);
    visuals.widgets.noninteractive.rounding = r;
    visuals.widgets.inactive.rounding = r;
    visuals.widgets.hovered.rounding = r;
    visuals.widgets.active.rounding = r;

    visuals.widgets.inactive.bg_fill = BG_CARD;
    visuals.widgets.inactive.weak_bg_fill = BG_CARD;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_SUBTLE);

    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(36, 46, 63);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT_CYAN);

    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(45, 58, 80);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT_CYAN);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    ctx.set_style(style);
}

fn escape_csv(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn format_sector_csv(sec: Option<f64>) -> String {
    match sec {
        Some(s) => format!("{:.3}", s),
        None => String::new(),
    }
}

fn parse_xml_file(path: &PathBuf, target_driver: &str) -> Option<Vec<SessionRecord>> {
    let mut reader = Reader::from_file(path).ok()?;
    reader.config_mut().trim_text(true);

    let filename = path.file_name()?.to_string_lossy().to_string();
    let mut date = extract_date_time_from_filename(&filename);
    let fallback_session = session_type_from_filename(&filename).to_string();

    let mut buf = Vec::new();
    let mut current_tag = String::new();
    let mut current_session_type = fallback_session.clone();
    let mut track = String::new();
    let mut is_dedicated = false;
    let mut server_name = String::new();

    let mut in_driver = false;
    let mut d_name = String::new();
    let mut d_car = String::new();
    let mut d_class = String::new();
    let mut d_is_player = false;
    let mut d_best_lap: Option<f64> = None;
    let mut d_best_s1: Option<f64> = None;
    let mut d_best_s2: Option<f64> = None;
    let mut d_best_s3: Option<f64> = None;

    let mut lap_s1: Option<f64> = None;
    let mut lap_s2: Option<f64> = None;
    let mut lap_s3: Option<f64> = None;

    let mut results = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if !in_driver {
                    if let Some(st) = session_type_from_tag(&tag) {
                        current_session_type = st.to_string();
                    }
                }

                if tag == "Driver" {
                    in_driver = true;
                    d_name.clear();
                    d_car.clear();
                    d_class.clear();
                    d_is_player = false;
                    d_best_lap = None;
                    d_best_s1 = None;
                    d_best_s2 = None;
                    d_best_s3 = None;
                } else if in_driver && tag == "Lap" {
                    lap_s1 = None;
                    lap_s2 = None;
                    lap_s3 = None;
                    for attr in e.attributes().flatten() {
                        if let Ok(val) = attr.unescape_value() {
                            if let Ok(sec) = val.parse::<f64>() {
                                match attr.key.as_ref() {
                                    b"s1" => lap_s1 = Some(sec),
                                    b"s2" => lap_s2 = Some(sec),
                                    b"s3" => lap_s3 = Some(sec),
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                current_tag = tag;
            }
            Ok(XmlEvent::Text(e)) => {
                let text = e.unescape().unwrap_or_default().to_string();
                if !in_driver {
                    if current_tag == "TrackCourse"
                        || (current_tag == "TrackVenue" && track.is_empty())
                    {
                        track = text;
                    } else if current_tag == "TimeString" {
                        if let Some(ts) = normalize_time_string(&text) {
                            date = ts;
                        }
                    } else if current_tag == "Dedicated" {
                        if text.trim() == "1" {
                            is_dedicated = true;
                        }
                    } else if current_tag == "ServerName" {
                        let trimmed = text.trim();
                        if !trimmed.is_empty() {
                            server_name = trimmed.to_string();
                        }
                    }
                } else {
                    match current_tag.as_str() {
                        "Name" => d_name = text,
                        "CarType" => d_car = text,
                        "CarClass" => d_class = text,
                        "isPlayer" => d_is_player = text == "1",
                        "BestLapTime" => {
                            if let Ok(sec) = text.parse::<f64>() {
                                if sec > 10.0 {
                                    update_min(&mut d_best_lap, Some(sec));
                                }
                            }
                        }
                        "Lap" => {
                            if let Ok(lap_sec) = text.parse::<f64>() {
                                if lap_sec > 10.0 {
                                    update_min(&mut d_best_lap, Some(lap_sec));
                                    update_min(&mut d_best_s1, lap_s1);
                                    update_min(&mut d_best_s2, lap_s2);
                                    update_min(&mut d_best_s3, lap_s3);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(XmlEvent::End(e)) => {
                let end_tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if end_tag == "Driver" && in_driver {
                    in_driver = false;
                    let name_matches = if target_driver.is_empty() {
                        d_is_player
                    } else {
                        d_name.to_lowercase().contains(target_driver)
                    };

                    if name_matches {
                        if let Some(lap_sec) = d_best_lap {
                            results.push(SessionRecord {
                                track: track.clone(),
                                car: d_car.clone(),
                                car_class: d_class.clone(),
                                driver_name: d_name.clone(),
                                best_lap_sec: lap_sec,
                                best_s1: d_best_s1,
                                best_s2: d_best_s2,
                                best_s3: d_best_s3,
                                session_type: current_session_type.clone(),
                                is_community: is_dedicated || !server_name.is_empty(),
                                server_name: server_name.clone(),
                                date: date.clone(),
                            });
                        }
                    }
                }
                current_tag.clear();
            }
            Ok(XmlEvent::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    Some(results)
}

fn format_lap_time(seconds: f64) -> String {
    let mins = (seconds / 60.0).floor() as u32;
    let rem = seconds - (mins as f64 * 60.0);
    format!("{}:{:06.3}", mins, rem)
}

fn format_sector(sec: Option<f64>) -> String {
    match sec {
        Some(s) => format!("{:.3}", s),
        None => "-".to_string(),
    }
}

fn sort_header_label(title: &str, active: bool, asc: bool) -> String {
    if !active {
        title.to_string()
    } else if asc {
        format!("{} ▲", title)
    } else {
        format!("{} ▼", title)
    }
}

fn class_badge_color(car_class: &str) -> egui::Color32 {
    let c = car_class.to_lowercase();
    if c.contains("hyp") {
        egui::Color32::from_rgb(239, 68, 68)
    } else if c.contains("lmp2") {
        egui::Color32::from_rgb(59, 130, 246)
    } else if c.contains("gt3") {
        egui::Color32::from_rgb(34, 197, 94)
    } else if c.contains("gte") {
        egui::Color32::from_rgb(245, 158, 11)
    } else {
        TEXT_MUTED
    }
}

fn session_badge_color(session: &str) -> egui::Color32 {
    match session {
        "Race" => ACCENT_RED,
        "Qualy" => ACCENT_AMBER,
        "Training" | "Practice" => ACCENT_CYAN,
        "Warmup" => ACCENT_PURPLE,
        _ => TEXT_MUTED,
    }
}

fn render_kpi_card(ui: &mut egui::Ui, label: &str, value: &str, accent: egui::Color32) {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .rounding(egui::Rounding::same(8.0_f32))
        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(label).size(11.0).color(TEXT_MUTED));
                ui.label(egui::RichText::new(value).size(16.0).strong().color(accent));
            });
        });
}

impl eframe::App for LmuPbApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.fs_rx {
            while rx.try_recv().is_ok() {
                self.pending_rescan = Some(Instant::now());
            }
        }
        if let Some(last_evt) = self.pending_rescan {
            if last_evt.elapsed() >= Duration::from_millis(600) {
                self.pending_rescan = None;
                self.scan_logs();
            } else {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }

        let (combos_shown, unique_tracks_count, total_runs, avg_delta_str) = {
            let filtered = self.filtered_records();
            let combos = filtered.len();
            let runs: u32 = filtered.iter().map(|r| r.sessions_count).sum();
            let tracks_count = filtered
                .iter()
                .map(|r| r.track.as_str())
                .collect::<HashSet<_>>()
                .len();
            let deltas: Vec<f64> = filtered.iter().filter_map(|r| r.ref_delta()).collect();
            let avg_str = if deltas.is_empty() {
                "-".to_string()
            } else {
                let avg = deltas.iter().sum::<f64>() / deltas.len() as f64;
                format!("{:+.3}s", avg)
            };
            (combos, tracks_count, runs, avg_str)
        };

        let mut need_rebuild = false;

        egui::TopBottomPanel::top("header_panel")
            .frame(
                egui::Frame::none()
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(16.0, 12.0))
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                // Row 1: Brand Title + Status Badge + Primary Actions
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("LC RACING")
                            .size(18.0)
                            .strong()
                            .color(ACCENT_CYAN),
                    );
                    ui.label(
                        egui::RichText::new("LMU RESULT TRACKER")
                            .size(18.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    );

                    if self.watching {
                        ui.add_space(8.0);
                        egui::Frame::none()
                            .fill(egui::Color32::from_rgb(20, 50, 35))
                            .stroke(egui::Stroke::new(1.0_f32, ACCENT_GREEN))
                            .rounding(egui::Rounding::same(12.0_f32))
                            .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("● LIVE WATCH")
                                        .size(11.0)
                                        .strong()
                                        .color(ACCENT_GREEN),
                                );
                            });
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Export CSV").clicked() {
                            self.export_csv();
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Scan Logs")
                                        .strong()
                                        .color(egui::Color32::BLACK),
                                )
                                .fill(ACCENT_CYAN),
                            )
                            .clicked()
                        {
                            self.save_config();
                            self.scan_logs();
                            self.start_watching(ctx.clone());
                        }
                    });
                });

                ui.add_space(10.0);

                // Row 2: KPI Summary Strip
                ui.horizontal(|ui| {
                    render_kpi_card(
                        ui,
                        "ROWS SHOWN",
                        &combos_shown.to_string(),
                        egui::Color32::WHITE,
                    );
                    render_kpi_card(ui, "TRACKS", &unique_tracks_count.to_string(), ACCENT_CYAN);
                    render_kpi_card(ui, "TOTAL RUNS", &total_runs.to_string(), ACCENT_GREEN);
                    render_kpi_card(ui, "AVG VS REF", &avg_delta_str, ACCENT_AMBER);
                });

                ui.add_space(10.0);

                // Row 3: Folder & Driver Scan Filter
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Folder:").color(TEXT_MUTED));
                    let dir_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.results_dir).desired_width(380.0),
                    );
                    if dir_resp.lost_focus() {
                        self.save_config();
                    }
                    if ui.button("Browse").clicked() {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            self.results_dir = folder.display().to_string();
                            self.save_config();
                            self.scan_logs();
                            self.start_watching(ctx.clone());
                        }
                    }

                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Scan Driver:").color(TEXT_MUTED));
                    let driver_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.driver_name)
                            .hint_text("Blank = isPlayer=1 (offline + online)")
                            .desired_width(210.0),
                    );
                    if driver_resp.lost_focus() {
                        self.save_config();
                    }
                });

                ui.add_space(6.0);

                // Row 4: Track, Session, Class & Search Filters
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Track:").color(TEXT_MUTED));
                    egui::ComboBox::from_id_salt("track_filter")
                        .width(185.0)
                        .selected_text(&self.track_filter)
                        .show_ui(ui, |ui| {
                            for t in &self.tracks {
                                ui.selectable_value(&mut self.track_filter, t.clone(), t);
                            }
                        });

                    ui.label(egui::RichText::new("Session:").color(TEXT_MUTED));
                    let prev_session = self.session_filter.clone();
                    egui::ComboBox::from_id_salt("session_filter")
                        .width(145.0)
                        .selected_text(&self.session_filter)
                        .show_ui(ui, |ui| {
                            for s in [
                                "All Sessions",
                                "Training / Practice",
                                "Qualy",
                                "Race",
                                "Warmup",
                            ] {
                                ui.selectable_value(&mut self.session_filter, s.to_string(), s);
                            }
                        });
                    if self.session_filter != prev_session {
                        need_rebuild = true;
                    }

                    ui.label(egui::RichText::new("Source:").color(TEXT_MUTED));
                    let prev_source = self.source_filter.clone();
                    egui::ComboBox::from_id_salt("source_filter")
                        .width(115.0)
                        .selected_text(&self.source_filter)
                        .show_ui(ui, |ui| {
                            for src in ["All Sources", "Community", "Local"] {
                                ui.selectable_value(&mut self.source_filter, src.to_string(), src);
                            }
                        });
                    if self.source_filter != prev_source {
                        need_rebuild = true;
                    }

                    ui.label(egui::RichText::new("Class:").color(TEXT_MUTED));
                    egui::ComboBox::from_id_salt("class_filter")
                        .width(90.0)
                        .selected_text(&self.class_filter)
                        .show_ui(ui, |ui| {
                            for c in &self.classes {
                                ui.selectable_value(&mut self.class_filter, c.clone(), c);
                            }
                        });

                    ui.label(egui::RichText::new("Driver:").color(TEXT_MUTED));
                    egui::ComboBox::from_id_salt("driver_filter")
                        .width(150.0)
                        .selected_text(&self.driver_filter)
                        .show_ui(ui, |ui| {
                            for d in &self.drivers {
                                ui.selectable_value(&mut self.driver_filter, d.clone(), d);
                            }
                        });

                    ui.label(egui::RichText::new("Search:").color(TEXT_MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search_filter)
                            .hint_text("Track, car, driver...")
                            .desired_width(155.0),
                    );
                });

                ui.add_space(4.0);

                // Row 5: Toggles
                ui.horizontal(|ui| {
                    let split_resp = ui.checkbox(
                        &mut self.split_by_session,
                        egui::RichText::new("Split by Session (Training / Practice / Qualy / Race)")
                            .color(ACCENT_CYAN),
                    );
                    if split_resp.changed() {
                        need_rebuild = true;
                        self.save_config();
                    }

                    ui.add_space(12.0);
                    let toggle_resp = ui.checkbox(
                        &mut self.purple_overall_sectors,
                        egui::RichText::new("Purple Overall Track Sectors").color(ACCENT_PURPLE),
                    );
                    if toggle_resp.changed() {
                        self.save_config();
                    }
                });

                ui.add_space(4.0);
                ui.label(egui::RichText::new(&self.status).size(11.5).color(TEXT_MUTED));
            });

        if need_rebuild {
            self.rebuild_records();
        }

        let mut clicked_sort: Option<SortColumn> = None;
        let mut edited_driver: Option<(String, String)> = None;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_APP)
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
            )
            .show(ctx, |ui| {
                let filtered = self.filtered_records();
                TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::initial(165.0).at_least(95.0)) // Track
                    .column(Column::initial(155.0).at_least(95.0)) // Car
                    .column(Column::initial(68.0))                 // Class
                    .column(Column::initial(125.0).at_least(90.0)) // Driver (Editable)
                    .column(Column::initial(82.0))                 // Best Lap
                    .column(Column::initial(78.0))                 // Ref Time
                    .column(Column::initial(80.0))                 // vs Ref
                    .column(Column::initial(82.0))                 // Theoretical
                    .column(Column::initial(62.0))                 // Best S1
                    .column(Column::initial(62.0))                 // Best S2
                    .column(Column::initial(62.0))                 // Best S3
                    .column(Column::initial(72.0))                 // Session
                    .column(Column::initial(86.0))                 // Source
                    .column(Column::initial(126.0))                // Date / Time
                    .column(Column::remainder())                   // Runs
                    .header(26.0, |mut header| {
                        header.col(|ui| {
                            let lbl = sort_header_label(
                                "Track",
                                self.sort_col == SortColumn::Track,
                                self.sort_asc,
                            );
                            if ui.button(egui::RichText::new(lbl).strong()).clicked() {
                                clicked_sort = Some(SortColumn::Track);
                            }
                        });
                        header.col(|ui| { ui.strong("Car"); });
                        header.col(|ui| { ui.strong("Class"); });
                        header.col(|ui| {
                            let lbl = sort_header_label(
                                "Driver ✎",
                                self.sort_col == SortColumn::Driver,
                                self.sort_asc,
                            );
                            if ui.button(egui::RichText::new(lbl).strong()).clicked() {
                                clicked_sort = Some(SortColumn::Driver);
                            }
                        });
                        header.col(|ui| {
                            let lbl = sort_header_label(
                                "Best Lap",
                                self.sort_col == SortColumn::BestLap,
                                self.sort_asc,
                            );
                            if ui.button(egui::RichText::new(lbl).strong()).clicked() {
                                clicked_sort = Some(SortColumn::BestLap);
                            }
                        });
                        header.col(|ui| { ui.strong("Ref Time"); });
                        header.col(|ui| {
                            let lbl = sort_header_label(
                                "vs Ref",
                                self.sort_col == SortColumn::Delta,
                                self.sort_asc,
                            );
                            if ui.button(egui::RichText::new(lbl).strong()).clicked() {
                                clicked_sort = Some(SortColumn::Delta);
                            }
                        });
                        header.col(|ui| { ui.strong("Theoretical"); });
                        header.col(|ui| { ui.strong("Best S1"); });
                        header.col(|ui| { ui.strong("Best S2"); });
                        header.col(|ui| { ui.strong("Best S3"); });
                        header.col(|ui| { ui.strong("Session"); });
                        header.col(|ui| {
                            let lbl = sort_header_label(
                                "Source",
                                self.sort_col == SortColumn::Source,
                                self.sort_asc,
                            );
                            if ui.button(egui::RichText::new(lbl).strong()).clicked() {
                                clicked_sort = Some(SortColumn::Source);
                            }
                        });
                        header.col(|ui| {
                            let lbl = sort_header_label(
                                "Date / Time",
                                self.sort_col == SortColumn::Date,
                                self.sort_asc,
                            );
                            if ui.button(egui::RichText::new(lbl).strong()).clicked() {
                                clicked_sort = Some(SortColumn::Date);
                            }
                        });
                        header.col(|ui| { ui.strong("Runs"); });
                    })
                    .body(|mut body| {
                        for rec in &filtered {
                            let overall = self
                                .track_overall_sectors
                                .get(&rec.track)
                                .copied()
                                .unwrap_or((None, None, None));

                            body.row(26.0, |mut row| {
                                row.col(|ui| {
                                    ui.label(egui::RichText::new(&rec.track).strong());
                                });
                                row.col(|ui| {
                                    ui.label(&rec.car);
                                });
                                row.col(|ui| {
                                    let col = class_badge_color(&rec.car_class);
                                    ui.label(egui::RichText::new(&rec.car_class).strong().color(col));
                                });
                                // Editable Driver cell
                                row.col(|ui| {
                                    let mut drv = self
                                        .driver_overrides
                                        .get(&rec.row_key)
                                        .cloned()
                                        .unwrap_or_else(|| rec.driver_name.clone());
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut drv)
                                            .desired_width(115.0)
                                            .hint_text("Assign driver..."),
                                    );
                                    if resp.changed() {
                                        edited_driver = Some((rec.row_key.clone(), drv));
                                    }
                                });
                                row.col(|ui| {
                                    ui.label(
                                        egui::RichText::new(format_lap_time(rec.best_lap_sec))
                                            .monospace()
                                            .strong()
                                            .color(ACCENT_GREEN),
                                    );
                                });
                                row.col(|ui| {
                                    let text = rec
                                        .ref_time()
                                        .map(format_lap_time)
                                        .unwrap_or_else(|| "-".to_string());
                                    ui.label(
                                        egui::RichText::new(text).monospace().color(TEXT_MUTED),
                                    );
                                });
                                row.col(|ui| {
                                    if let (Some(ref_t), Some(delta)) =
                                        (rec.ref_time(), rec.ref_delta())
                                    {
                                        let pct = (rec.best_lap_sec / ref_t) * 100.0;
                                        let color = if delta <= 0.0 {
                                            ACCENT_PURPLE
                                        } else if pct <= 101.5 {
                                            ACCENT_GREEN
                                        } else if pct <= 103.5 {
                                            ACCENT_AMBER
                                        } else {
                                            ACCENT_RED
                                        };
                                        ui.label(
                                            egui::RichText::new(format!("{:+.3}s", delta))
                                                .monospace()
                                                .strong()
                                                .color(color),
                                        )
                                        .on_hover_text(format!("{:.2}% of community ref pace", pct));
                                    } else {
                                        ui.label(egui::RichText::new("-").color(TEXT_MUTED));
                                    }
                                });
                                row.col(|ui| {
                                    let text = rec
                                        .theoretical_best()
                                        .map(format_lap_time)
                                        .unwrap_or_else(|| "-".to_string());
                                    ui.label(
                                        egui::RichText::new(text)
                                            .monospace()
                                            .strong()
                                            .color(ACCENT_PURPLE),
                                    );
                                });
                                // S1
                                row.col(|ui| {
                                    let is_purple = self.purple_overall_sectors
                                        && is_best_match(rec.best_s1, overall.0);
                                    let rt = egui::RichText::new(format_sector(rec.best_s1))
                                        .monospace();
                                    ui.label(if is_purple {
                                        rt.strong().color(ACCENT_PURPLE)
                                    } else {
                                        rt
                                    });
                                });
                                // S2
                                row.col(|ui| {
                                    let is_purple = self.purple_overall_sectors
                                        && is_best_match(rec.best_s2, overall.1);
                                    let rt = egui::RichText::new(format_sector(rec.best_s2))
                                        .monospace();
                                    ui.label(if is_purple {
                                        rt.strong().color(ACCENT_PURPLE)
                                    } else {
                                        rt
                                    });
                                });
                                // S3
                                row.col(|ui| {
                                    let is_purple = self.purple_overall_sectors
                                        && is_best_match(rec.best_s3, overall.2);
                                    let rt = egui::RichText::new(format_sector(rec.best_s3))
                                        .monospace();
                                    ui.label(if is_purple {
                                        rt.strong().color(ACCENT_PURPLE)
                                    } else {
                                        rt
                                    });
                                });
                                row.col(|ui| {
                                    let col = session_badge_color(&rec.session_type);
                                    ui.label(
                                        egui::RichText::new(&rec.session_type).strong().color(col),
                                    );
                                });
                                row.col(|ui| {
                                    let (label, col, tip) = if rec.is_community {
                                        let tip_txt = if rec.server_name.is_empty() {
                                            "Online / Community Server".to_string()
                                        } else {
                                            format!("Server: {}", rec.server_name)
                                        };
                                        ("Community", ACCENT_CYAN, tip_txt)
                                    } else {
                                        ("Local", TEXT_MUTED, "Offline / Local Session".to_string())
                                    };
                                    ui.label(egui::RichText::new(label).strong().color(col))
                                        .on_hover_text(tip);
                                });
                                row.col(|ui| {
                                    ui.label(
                                        egui::RichText::new(&rec.date).monospace().color(TEXT_MUTED),
                                    );
                                });
                                row.col(|ui| {
                                    ui.label(rec.sessions_count.to_string());
                                });
                            });
                        }
                    });
            });

        if let Some((key, new_driver)) = edited_driver {
            if new_driver.trim().is_empty() {
                self.driver_overrides.remove(&key);
            } else {
                self.driver_overrides.insert(key, new_driver);
            }
            self.save_driver_overrides();
            self.refresh_driver_options(false);
        }

        if let Some(col) = clicked_sort {
            self.toggle_sort(col);
        }
    }
}

fn load_app_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec(),
        width: 256,
        height: 256,
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1560.0, 700.0])
            .with_icon(std::sync::Arc::new(load_app_icon())),
        ..Default::default()
    };
    eframe::run_native(
        "LC Racing - LMU Result Tracker",
        options,
        Box::new(|cc| Ok(Box::new(LmuPbApp::new(cc.egui_ctx.clone())))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_lap_time() {
        assert_eq!(format_lap_time(104.4046), "1:44.405");
        assert_eq!(format_lap_time(65.002), "1:05.002");
    }

    #[test]
    fn test_escape_csv() {
        assert_eq!(escape_csv("Spa-Francorchamps"), "Spa-Francorchamps");
        assert_eq!(escape_csv("Monza, GP"), "\"Monza, GP\"");
    }

    #[test]
    fn test_community_ref_time() {
        assert!(community_ref_time("Circuit de Spa-Francorchamps", "LMGT3").is_some());
        assert!(community_ref_time("Bahrain International Circuit", "Hypercar").is_some());
    }

    #[test]
    fn test_extract_date_time() {
        assert_eq!(
            extract_date_time_from_filename("2026_12_23_18_45_12-34R1.xml"),
            "2026-12-23 18:45"
        );
        assert_eq!(
            normalize_time_string("2026/12/23 18:45:12").as_deref(),
            Some("2026-12-23 18:45")
        );
    }

    #[test]
    fn test_session_tag_detection() {
        assert_eq!(session_type_from_tag("TestDay"), Some("Training"));
        assert_eq!(session_type_from_tag("Practice1"), Some("Practice"));
        assert_eq!(session_type_from_tag("Qualify"), Some("Qualy"));
        assert_eq!(session_type_from_tag("Warmup"), Some("Warmup"));
        assert_eq!(session_type_from_tag("Race"), Some("Race"));
    }

    #[test]
    fn test_config_and_overrides_roundtrip() {
        let tmp_cfg = env::temp_dir().join("lmu_pb_test_config_v4.txt");
        save_config_to(&tmp_cfg, r"I:\LMU\Results", "Luis Clement", true, true);
        let loaded = load_config_from(&tmp_cfg);
        let _ = fs::remove_file(&tmp_cfg);
        assert_eq!(loaded.results_dir.as_deref(), Some(r"I:\LMU\Results"));
        assert_eq!(loaded.driver_name.as_deref(), Some("Luis Clement"));
        assert_eq!(loaded.purple_overall_sectors, Some(true));
        assert_eq!(loaded.split_by_session, Some(true));

        let tmp_ov = env::temp_dir().join("lmu_pb_test_overrides_v4.txt");
        let mut map = HashMap::new();
        map.insert(
            "Spa|Ferrari 296 LMGT3|Training".to_string(),
            "Guest Driver".to_string(),
        );
        save_driver_overrides_to(&tmp_ov, &map);
        let loaded_ov = load_driver_overrides_from(&tmp_ov);
        let _ = fs::remove_file(&tmp_ov);
        assert_eq!(
            loaded_ov.get("Spa|Ferrari 296 LMGT3|Training").map(|s| s.as_str()),
            Some("Guest Driver")
        );
    }

    #[test]
    fn test_driver_dropdown_options_include_overrides() {
        let records = vec![
            PersonalBest {
                row_key: "Spa|Ferrari 296 LMGT3|Race".to_string(),
                track: "Spa".to_string(),
                car: "Ferrari 296 LMGT3".to_string(),
                car_class: "LMGT3".to_string(),
                driver_name: "Luis Clement".to_string(),
                best_lap_sec: 139.5,
                best_s1: None,
                best_s2: None,
                best_s3: None,
                session_type: "Race".to_string(),
                is_community: true,
                server_name: "LMU Daily Race".to_string(),
                date: "2026-12-23 18:45".to_string(),
                sessions_count: 1,
            },
            PersonalBest {
                row_key: "Monza|Ferrari 296 LMGT3|Training".to_string(),
                track: "Monza".to_string(),
                car: "Ferrari 296 LMGT3".to_string(),
                car_class: "LMGT3".to_string(),
                driver_name: "Luis Clement".to_string(),
                best_lap_sec: 108.2,
                best_s1: None,
                best_s2: None,
                best_s3: None,
                session_type: "Training".to_string(),
                is_community: false,
                server_name: String::new(),
                date: "2026-12-23 19:10".to_string(),
                sessions_count: 1,
            },
        ];
        let mut overrides = HashMap::new();
        overrides.insert(
            "Monza|Ferrari 296 LMGT3|Training".to_string(),
            "Guest Driver".to_string(),
        );

        let opts = collect_driver_options(&records, &overrides);
        assert_eq!(
            opts,
            vec![
                "All Drivers".to_string(),
                "Guest Driver".to_string(),
                "Luis Clement".to_string(),
            ]
        );
    }

    #[test]
    fn test_source_filter() {
        assert!(source_matches_filter(true, "All Sources"));
        assert!(source_matches_filter(false, "All Sources"));
        assert!(source_matches_filter(true, "Community"));
        assert!(!source_matches_filter(false, "Community"));
        assert!(source_matches_filter(false, "Local"));
        assert!(!source_matches_filter(true, "Local"));
        assert_eq!(source_label(true), "Community");
        assert_eq!(source_label(false), "Local");
    }

    #[test]
    fn test_app_icon_dimensions() {
        let icon = load_app_icon();
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), (256 * 256 * 4) as usize);
    }
}
