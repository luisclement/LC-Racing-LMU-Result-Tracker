#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icons;
mod look;

use eframe::egui;
use egui_extras::{Column, TableBuilder};
use look::*;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use quick_xml::events::Event as XmlEvent;
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
struct RaceFinish {
    date: String,
    position: Option<u32>,
    class_position: Option<u32>,
    grid_pos: Option<u32>,
    class_grid_pos: Option<u32>,
    finish_status: String,
    fuel_start: Option<f64>,
    fuel_end: Option<f64>,
    ve_start: Option<f64>,
    ve_end: Option<f64>,
}

#[derive(Clone, Debug)]
struct SessionRecord {
    source_file: String,
    track: String,
    car: String,
    car_class: String,
    driver_name: String,
    best_lap_sec: Option<f64>,
    best_s1: Option<f64>,
    best_s2: Option<f64>,
    best_s3: Option<f64>,
    session_type: String,
    is_server_community: bool,
    server_name: String,
    position: Option<u32>,
    class_position: Option<u32>,
    grid_pos: Option<u32>,
    class_grid_pos: Option<u32>,
    finish_status: String,
    fuel_start: Option<f64>,
    fuel_end: Option<f64>,
    ve_start: Option<f64>,
    ve_end: Option<f64>,
    laps_completed: u32,
    date: String,
}

#[derive(Clone, Debug)]
struct PersonalBest {
    row_key: String,
    track: String,
    car: String,
    car_class: String,
    driver_name: String,
    best_lap_sec: Option<f64>,
    best_s1: Option<f64>,
    best_s2: Option<f64>,
    best_s3: Option<f64>,
    session_type: String,
    is_community: bool,
    server_name: String,
    best_position: Option<u32>,
    best_class_position: Option<u32>,
    race_finishes: Vec<RaceFinish>,
    fuel_start: Option<f64>,
    fuel_end: Option<f64>,
    ve_start: Option<f64>,
    ve_end: Option<f64>,
    laps_completed: u32,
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
        match (self.best_lap_sec, self.ref_time()) {
            (Some(lap), Some(r)) => Some(lap - r),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortColumn {
    Track,
    Driver,
    BestLap,
    Delta,
    Pos,
    FuelRatio,
    Source,
    Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ColumnId {
    Track,
    Car,
    Class,
    Driver,
    BestLap,
    RefTime,
    VsRef,
    Theoretical,
    S1,
    S2,
    S3,
    Session,
    Pos,
    Fuel,
    Ve,
    FuelRatio,
    Source,
    DateTime,
    Runs,
}

impl ColumnId {
    const ALL: &'static [ColumnId] = &[
        ColumnId::Track,
        ColumnId::Car,
        ColumnId::Class,
        ColumnId::Driver,
        ColumnId::BestLap,
        ColumnId::RefTime,
        ColumnId::VsRef,
        ColumnId::Theoretical,
        ColumnId::S1,
        ColumnId::S2,
        ColumnId::S3,
        ColumnId::Session,
        ColumnId::Pos,
        ColumnId::Fuel,
        ColumnId::Ve,
        ColumnId::FuelRatio,
        ColumnId::Source,
        ColumnId::DateTime,
        ColumnId::Runs,
    ];

    fn key(self) -> &'static str {
        match self {
            ColumnId::Track => "track",
            ColumnId::Car => "car",
            ColumnId::Class => "class",
            ColumnId::Driver => "driver",
            ColumnId::BestLap => "best_lap",
            ColumnId::RefTime => "ref_time",
            ColumnId::VsRef => "vs_ref",
            ColumnId::Theoretical => "theoretical",
            ColumnId::S1 => "s1",
            ColumnId::S2 => "s2",
            ColumnId::S3 => "s3",
            ColumnId::Session => "session",
            ColumnId::Pos => "pos",
            ColumnId::Fuel => "fuel",
            ColumnId::Ve => "ve",
            ColumnId::FuelRatio => "fuel_ratio",
            ColumnId::Source => "source",
            ColumnId::DateTime => "date_time",
            ColumnId::Runs => "runs",
        }
    }

    fn from_key(k: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.key() == k)
    }

    fn label(self) -> &'static str {
        match self {
            ColumnId::Track => "Track",
            ColumnId::Car => "Car",
            ColumnId::Class => "Class",
            ColumnId::Driver => "Driver",
            ColumnId::BestLap => "Best Lap",
            ColumnId::RefTime => "Ref Time",
            ColumnId::VsRef => "vs Ref",
            ColumnId::Theoretical => "Theoretical",
            ColumnId::S1 => "Best S1",
            ColumnId::S2 => "Best S2",
            ColumnId::S3 => "Best S3",
            ColumnId::Session => "Session",
            ColumnId::Pos => "Pos",
            ColumnId::Fuel => "Fuel",
            ColumnId::Ve => "VE",
            ColumnId::FuelRatio => "Fuel Ratio",
            ColumnId::Source => "Source",
            ColumnId::DateTime => "Date / Time",
            ColumnId::Runs => "Runs",
        }
    }

    fn column_spec(self, k: f32) -> Column {
        match self {
            ColumnId::Track => Column::initial(165.0 * k).at_least(95.0 * k),
            ColumnId::Car => Column::initial(155.0 * k).at_least(95.0 * k),
            ColumnId::Class => Column::initial(64.0 * k),
            ColumnId::Driver => Column::initial(125.0 * k).at_least(90.0 * k),
            ColumnId::BestLap => Column::initial(82.0 * k),
            ColumnId::RefTime => Column::initial(78.0 * k),
            ColumnId::VsRef => Column::initial(80.0 * k),
            ColumnId::Theoretical => Column::initial(82.0 * k),
            ColumnId::S1 => Column::initial(62.0 * k),
            ColumnId::S2 => Column::initial(62.0 * k),
            ColumnId::S3 => Column::initial(62.0 * k),
            ColumnId::Session => Column::initial(72.0 * k),
            ColumnId::Pos => Column::initial(74.0 * k),
            ColumnId::Fuel => Column::initial(86.0 * k),
            ColumnId::Ve => Column::initial(86.0 * k),
            ColumnId::FuelRatio => Column::initial(84.0 * k),
            ColumnId::Source => Column::initial(84.0 * k),
            ColumnId::DateTime => Column::initial(124.0 * k),
            ColumnId::Runs => Column::initial(48.0 * k),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct AppConfig {
    results_dir: Option<String>,
    driver_name: Option<String>,
    my_driver_name: Option<String>,
    purple_overall_sectors: Option<bool>,
    split_by_session: Option<bool>,
    show_all_sessions: Option<bool>,
    live_capture_enabled: Option<bool>,
    hidden_columns: Vec<String>,
    colour: Option<String>,
    text_size: Option<String>,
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

fn live_resources_path() -> PathBuf {
    config_dir().join("live_resources.txt")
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
                    "my_driver_name" => cfg.my_driver_name = Some(val),
                    "purple_overall_sectors" => {
                        cfg.purple_overall_sectors = Some(val == "true" || val == "1");
                    }
                    "split_by_session" => {
                        cfg.split_by_session = Some(val == "true" || val == "1");
                    }
                    "show_all_sessions" => {
                        cfg.show_all_sessions = Some(val == "true" || val == "1");
                    }
                    "live_capture_enabled" => {
                        cfg.live_capture_enabled = Some(val == "true" || val == "1");
                    }
                    "colour" => cfg.colour = Some(val),
                    "text_size" => cfg.text_size = Some(val),
                    "hidden_columns" => {
                        cfg.hidden_columns = val
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                    }
                    _ => {}
                }
            }
        }
    }
    cfg
}

#[allow(clippy::too_many_arguments)]
fn save_config_to(
    path: &Path,
    results_dir: &str,
    driver_name: &str,
    my_driver_name: &str,
    purple_overall: bool,
    split_by_session: bool,
    show_all_sessions: bool,
    live_capture_enabled: bool,
    hidden_columns: &HashSet<ColumnId>,
    look: &Look,
) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut hidden_keys: Vec<&str> = hidden_columns.iter().map(|c| c.key()).collect();
    hidden_keys.sort();
    let content = format!(
        "results_dir={}\ndriver_name={}\nmy_driver_name={}\npurple_overall_sectors={}\nsplit_by_session={}\nshow_all_sessions={}\nlive_capture_enabled={}\nhidden_columns={}\ncolour={}\ntext_size={}\n",
        results_dir.trim(),
        driver_name.trim(),
        my_driver_name.trim(),
        purple_overall,
        split_by_session,
        show_all_sessions,
        live_capture_enabled,
        hidden_keys.join(","),
        look.colour,
        look.text_size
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

fn is_my_driver(driver_name: &str, my_driver_name: &str) -> bool {
    let mine = my_driver_name.trim().to_lowercase();
    if mine.is_empty() {
        return true;
    }
    driver_name.to_lowercase().contains(&mine)
}

fn classify_is_community(
    is_server_community: bool,
    driver_name: &str,
    my_driver_name: &str,
) -> bool {
    is_server_community || !is_my_driver(driver_name, my_driver_name)
}

fn update_min_u32(slot: &mut Option<u32>, candidate: Option<u32>) {
    if let Some(c) = candidate {
        if c > 0 {
            *slot = Some(match *slot {
                Some(existing) => existing.min(c),
                None => c,
            });
        }
    }
}

fn format_position(pos: Option<u32>, class_pos: Option<u32>) -> String {
    match (pos, class_pos) {
        (Some(p), Some(cp)) if p != cp => format!("P{} (C{})", p, cp),
        (Some(p), _) => format!("P{}", p),
        (None, Some(cp)) => format!("C{}", cp),
        (None, None) => "-".to_string(),
    }
}

fn format_race_history_tooltip(rec: &PersonalBest) -> String {
    if rec.race_finishes.is_empty() {
        return match (rec.best_position, rec.best_class_position) {
            (Some(p), Some(cp)) if p != cp => {
                format!("{} best: P{} overall (P{} in class)", rec.session_type, p, cp)
            }
            (Some(p), _) => format!("{} best: P{}", rec.session_type, p),
            _ => String::new(),
        };
    }

    let mut lines = Vec::with_capacity(rec.race_finishes.len() + 1);
    lines.push(format!(
        "Race Finishes ({} {}):",
        rec.race_finishes.len(),
        if rec.race_finishes.len() == 1 { "race" } else { "races" }
    ));
    for rf in &rec.race_finishes {
        let pos_txt = format_position(rf.position, rf.class_position);
        let grid_txt = match (rf.grid_pos, rf.class_grid_pos) {
            (Some(g), Some(cg)) if g != cg => format!(" | Grid: P{} (C{})", g, cg),
            (Some(g), _) => format!(" | Grid: P{}", g),
            _ => String::new(),
        };
        let status_txt = if rf.finish_status.is_empty() || rf.finish_status == "None" {
            String::new()
        } else {
            format!(" | {}", rf.finish_status)
        };
        let fuel_txt = match (rf.fuel_start, rf.fuel_end) {
            (Some(fs), Some(fe)) => format!(" | Fuel: {}→{}", format_fuel_short(fs), format_fuel_short(fe)),
            (Some(fs), None) => format!(" | Fuel: {}", format_fuel_short(fs)),
            _ => String::new(),
        };
        let ve_txt = match (rf.ve_start, rf.ve_end) {
            (Some(vs), Some(ve)) => format!(" | VE: {}→{}", format_ve_short(vs), format_ve_short(ve)),
            (Some(vs), None) => format!(" | VE: {}", format_ve_short(vs)),
            _ => String::new(),
        };
        lines.push(format!("{}  —  {}{}{}{}{}", rf.date, pos_txt, grid_txt, status_txt, fuel_txt, ve_txt));
    }
    lines.join("\n")
}

fn format_fuel_short(v: f64) -> String {
    if v <= 1.05 {
        format!("{:.0}%", (v * 100.0).clamp(0.0, 100.0))
    } else {
        format!("{:.1}L", v)
    }
}

fn format_fuel_detailed(v: f64) -> String {
    if v <= 1.05 {
        format!("{:.1}%", (v * 100.0).clamp(0.0, 100.0))
    } else {
        format!("{:.2} L", v)
    }
}

fn format_fuel_cell(session_type: &str, start: Option<f64>, end: Option<f64>) -> String {
    if session_type == "Race" {
        match (start, end) {
            (Some(s), Some(e)) => format!("{}→{}", format_fuel_short(s), format_fuel_short(e)),
            (Some(s), None) => format_fuel_short(s),
            (None, Some(e)) => format!("?→{}", format_fuel_short(e)),
            (None, None) => "-".to_string(),
        }
    } else {
        match start {
            Some(s) => format_fuel_short(s),
            None => "-".to_string(),
        }
    }
}

fn format_fuel_tooltip(rec: &PersonalBest) -> String {
    match (rec.fuel_start, rec.fuel_end) {
        (Some(s), Some(e)) => {
            let delta = s - e;
            let delta_str = if s <= 1.05 && e <= 1.05 {
                if delta >= 0.0 {
                    format!("{:.1}% used", delta * 100.0)
                } else {
                    format!("+{:.1}% (refueled)", -delta * 100.0)
                }
            } else if delta >= 0.0 {
                format!("{:.2} L used", delta)
            } else {
                format!("+{:.2} L (refueled)", -delta)
            };
            format!(
                "{} Fuel\nStart: {}\nEnd: {}\nNet: {}",
                rec.session_type,
                format_fuel_detailed(s),
                format_fuel_detailed(e),
                delta_str
            )
        }
        (Some(s), None) => format!("{} Start Fuel: {}", rec.session_type, format_fuel_detailed(s)),
        (None, Some(e)) => format!("{} End Fuel: {}", rec.session_type, format_fuel_detailed(e)),
        (None, None) => {
            "No fuel data in XML (LMU omits per-lap fuel in some multiplayer sessions)".to_string()
        }
    }
}

fn class_uses_ve(car_class: &str) -> bool {
    let c = car_class.to_lowercase();
    c.contains("hyp") || c.contains("gt3")
}

fn ve_to_percent(v: f64) -> f64 {
    if v <= 1.05 {
        (v * 100.0).clamp(0.0, 100.0)
    } else {
        v.clamp(0.0, 100.0)
    }
}

fn format_ve_short(v: f64) -> String {
    format!("{:.0}%", ve_to_percent(v))
}

fn format_ve_detailed(v: f64) -> String {
    format!("{:.1}%", ve_to_percent(v))
}

fn format_ve_cell(session_type: &str, start: Option<f64>, end: Option<f64>) -> String {
    if session_type == "Race" {
        match (start, end) {
            (Some(s), Some(e)) => format!("{}→{}", format_ve_short(s), format_ve_short(e)),
            (Some(s), None) => format_ve_short(s),
            (None, Some(e)) => format!("?→{}", format_ve_short(e)),
            (None, None) => "-".to_string(),
        }
    } else {
        match start {
            Some(s) => format_ve_short(s),
            None => "-".to_string(),
        }
    }
}

fn format_ve_tooltip(rec: &PersonalBest) -> String {
    match (rec.ve_start, rec.ve_end) {
        (Some(s), Some(e)) => {
            let sp = ve_to_percent(s);
            let ep = ve_to_percent(e);
            let delta = sp - ep;
            let delta_str = if delta >= 0.0 {
                format!("{:.1}% used", delta)
            } else {
                format!("+{:.1}% (recharged)", -delta)
            };
            format!(
                "{} Virtual Energy\nStart: {:.1}%\nEnd: {:.1}%\nNet: {}",
                rec.session_type, sp, ep, delta_str
            )
        }
        (Some(s), None) => format!(
            "{} Start Virtual Energy: {}",
            rec.session_type,
            format_ve_detailed(s)
        ),
        (None, Some(e)) => format!(
            "{} End Virtual Energy: {}",
            rec.session_type,
            format_ve_detailed(e)
        ),
        (None, None) => {
            if class_uses_ve(&rec.car_class) {
                "No Virtual Energy data in XML (LMU omits per-lap VE in some multiplayer sessions)"
                    .to_string()
            } else {
                "Virtual Energy applies to Hypercar and LMGT3 classes only".to_string()
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct LiveResourceEntry {
    fuel_start: Option<f64>,
    fuel_end: Option<f64>,
    ve_start: Option<f64>,
    ve_end: Option<f64>,
}

fn normalize_live_key(track: &str, session_type: &str, driver_name: &str) -> String {
    format!(
        "{}|{}|{}",
        track.trim().to_lowercase(),
        session_type.trim().to_lowercase(),
        driver_name.trim().to_lowercase()
    )
}

fn format_opt_f64(v: Option<f64>) -> String {
    v.map(|x| format!("{:.5}", x)).unwrap_or_default()
}

fn parse_opt_f64(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        t.parse::<f64>().ok()
    }
}

fn load_live_resources_from(path: &Path) -> HashMap<String, LiveResourceEntry> {
    let mut map = HashMap::new();
    if let Ok(content) = fs::read_to_string(path) {
        for line in content.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 5 && !parts[0].is_empty() {
                map.insert(
                    parts[0].to_string(),
                    LiveResourceEntry {
                        fuel_start: parse_opt_f64(parts[1]),
                        fuel_end: parse_opt_f64(parts[2]),
                        ve_start: parse_opt_f64(parts[3]),
                        ve_end: parse_opt_f64(parts[4]),
                    },
                );
            }
        }
    }
    map
}

fn save_live_resources_to(path: &Path, map: &HashMap<String, LiveResourceEntry>) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut lines: Vec<String> = map
        .iter()
        .map(|(k, v)| {
            format!(
                "{}\t{}\t{}\t{}\t{}",
                k,
                format_opt_f64(v.fuel_start),
                format_opt_f64(v.fuel_end),
                format_opt_f64(v.ve_start),
                format_opt_f64(v.ve_end)
            )
        })
        .collect();
    lines.sort();
    let _ = fs::write(path, lines.join("\n"));
}

#[derive(Clone, Debug, Default)]
struct LiveApiSharedState {
    connected: bool,
    status_text: String,
    dirty_resources: bool,
    resources: HashMap<String, LiveResourceEntry>,
    my_driver_name: String,
}

fn normalize_rest_session(raw: &str) -> &'static str {
    let u = raw.to_uppercase();
    if u.contains("RACE") {
        "Race"
    } else if u.contains("QUAL") {
        "Qualy"
    } else if u.contains("WARM") {
        "Warmup"
    } else if u.contains("TEST") {
        "Training"
    } else {
        "Practice"
    }
}

fn http_get_local_6397(path: &str) -> Option<String> {
    let addr: SocketAddr = "127.0.0.1:6397".parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(220)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(350)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));

    let req = format!(
        "GET {} HTTP/1.1\r\nHost: 127.0.0.1:6397\r\nConnection: close\r\nAccept: application/json\r\n\r\n",
        path
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (headers, body) = text.split_once("\r\n\r\n")?;
    if !headers.starts_with("HTTP/1.1 200") && !headers.starts_with("HTTP/1.0 200") {
        return None;
    }

    if headers.to_lowercase().contains("transfer-encoding: chunked") {
        let mut decoded = String::new();
        let mut rest = body;
        while let Some((size_hex, after_size)) = rest.split_once("\r\n") {
            let size = usize::from_str_radix(size_hex.trim(), 16).unwrap_or(0);
            if size == 0 || after_size.len() < size {
                break;
            }
            decoded.push_str(&after_size[..size]);
            rest = after_size[size..].trim_start_matches("\r\n");
        }
        Some(decoded)
    } else {
        Some(body.to_string())
    }
}

fn json_f64_any(obj: &serde_json::Value, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(v) = obj.get(*k).and_then(|x| x.as_f64()) {
            if v.is_finite() && v >= 0.0 {
                return Some(v);
            }
        }
    }
    None
}

fn json_str_any<'a>(obj: &'a serde_json::Value, keys: &[&str]) -> &'a str {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(|x| x.as_str()) {
            if !s.trim().is_empty() {
                return s.trim();
            }
        }
    }
    ""
}

#[derive(Clone, Debug)]
struct LiveSample {
    track: String,
    session_type: String,
    driver_name: String,
    car_class: String,
    fuel: Option<f64>,
    ve: Option<f64>,
}

fn parse_lmu_rest_snapshot(
    session_json: &str,
    standings_json: &str,
    my_driver_name: &str,
) -> Option<LiveSample> {
    let sess: serde_json::Value = serde_json::from_str(session_json).ok()?;
    let track = json_str_any(&sess, &["trackName", "track", "venueName"]).to_string();
    if track.is_empty() {
        return None;
    }
    let session_type =
        normalize_rest_session(json_str_any(&sess, &["session", "sessionType"])).to_string();

    let standings: serde_json::Value = serde_json::from_str(standings_json).ok()?;
    let arr = standings.as_array()?;
    let mine = my_driver_name.trim().to_lowercase();

    let player_obj = arr
        .iter()
        .find(|v| {
            v.get("player").and_then(|b| b.as_bool()) == Some(true)
                || v.get("isPlayer").and_then(|b| b.as_bool()) == Some(true)
        })
        .or_else(|| {
            if mine.is_empty() {
                None
            } else {
                arr.iter().find(|v| {
                    json_str_any(v, &["driverName", "name"])
                        .to_lowercase()
                        .contains(&mine)
                })
            }
        })?;

    let driver_name = json_str_any(player_obj, &["driverName", "name"]).to_string();
    let car_class = json_str_any(player_obj, &["carClass", "vehicleClass"]).to_string();
    let fuel = json_f64_any(player_obj, &["fuelFraction", "fuel"])
        .filter(|&v| v > 0.0001);
    let ve = json_f64_any(
        player_obj,
        &["veFraction", "virtualEnergy", "virtualEnergyFraction", "ve"],
    )
    .filter(|&v| v > 0.0001);

    Some(LiveSample {
        track,
        session_type,
        driver_name,
        car_class,
        fuel,
        ve,
    })
}

fn spawn_live_capture_thread(
    enabled: Arc<AtomicBool>,
    shared: Arc<Mutex<LiveApiSharedState>>,
    ctx: egui::Context,
) {
    thread::spawn(move || {
        let mut active_key = String::new();
        let mut active_entry = LiveResourceEntry::default();

        loop {
            if !enabled.load(Ordering::Relaxed) {
                if let Ok(mut st) = shared.lock() {
                    if st.connected || !st.status_text.is_empty() {
                        st.connected = false;
                        st.status_text.clear();
                        ctx.request_repaint();
                    }
                }
                thread::sleep(Duration::from_millis(600));
                continue;
            }

            let my_name = shared
                .lock()
                .map(|s| s.my_driver_name.clone())
                .unwrap_or_default();

            let sample_opt = match (
                http_get_local_6397("/rest/watch/sessionInfo"),
                http_get_local_6397("/rest/watch/standings"),
            ) {
                (Some(s_json), Some(st_json)) => {
                    parse_lmu_rest_snapshot(&s_json, &st_json, &my_name)
                }
                _ => None,
            };

            if let Some(sample) = sample_opt {
                let key = normalize_live_key(&sample.track, &sample.session_type, &sample.driver_name);
                if key != active_key {
                    active_key = key.clone();
                    active_entry = LiveResourceEntry::default();
                }

                let mut changed = false;
                if let Some(f) = sample.fuel {
                    if active_entry.fuel_start.is_none() {
                        active_entry.fuel_start = Some(f);
                        changed = true;
                    }
                    if active_entry.fuel_end.map(|e| (e - f).abs() > 0.0005).unwrap_or(true) {
                        active_entry.fuel_end = Some(f);
                        changed = true;
                    }
                }
                if class_uses_ve(&sample.car_class) {
                    if let Some(v) = sample.ve {
                        if active_entry.ve_start.is_none() {
                            active_entry.ve_start = Some(v);
                            changed = true;
                        }
                        if active_entry.ve_end.map(|e| (e - v).abs() > 0.0005).unwrap_or(true) {
                            active_entry.ve_end = Some(v);
                            changed = true;
                        }
                    }
                }

                let f_str = sample.fuel.map(format_fuel_short).unwrap_or_else(|| "-".to_string());
                let v_str = if class_uses_ve(&sample.car_class) {
                    sample.ve.map(format_ve_short).unwrap_or_else(|| "-".to_string())
                } else {
                    "N/A".to_string()
                };
                let summary = format!(
                    "{} • {} • Fuel {} • VE {}",
                    sample.track, sample.session_type, f_str, v_str
                );

                if let Ok(mut st) = shared.lock() {
                    st.connected = true;
                    st.status_text = summary;
                    if changed && (active_entry.fuel_start.is_some() || active_entry.ve_start.is_some()) {
                        st.resources.insert(key, active_entry.clone());
                        save_live_resources_to(&live_resources_path(), &st.resources);
                        st.dirty_resources = true;
                    }
                }
                ctx.request_repaint();
                thread::sleep(Duration::from_secs(2));
            } else {
                if let Ok(mut st) = shared.lock() {
                    if st.connected || st.status_text != "Waiting for LMU (port 6397)" {
                        st.connected = false;
                        st.status_text = "Waiting for LMU (port 6397)".to_string();
                        ctx.request_repaint();
                    }
                }
                thread::sleep(Duration::from_secs(4));
            }
        }
    });
}

#[derive(Clone, Debug)]
enum FuelRatioInfo {
    /// Hypercar / LMGT3: Fuel tank % used per 1% Virtual Energy used
    VeRatio {
        measured: f64,
        recommended: f64,
        fuel_used_pct: f64,
        ve_used_pct: f64,
    },
    /// LMP2 / GTE: Fuel burn per lap
    PerLap {
        per_lap: f64,
        is_fraction: bool,
        laps: u32,
    },
}

fn compute_fuel_ratio(
    car_class: &str,
    fuel_start: Option<f64>,
    fuel_end: Option<f64>,
    ve_start: Option<f64>,
    ve_end: Option<f64>,
    laps_completed: u32,
) -> Option<FuelRatioInfo> {
    let (fs, fe) = (fuel_start?, fuel_end?);
    let fuel_used = fs - fe;
    if fuel_used <= 0.001 {
        return None;
    }

    if class_uses_ve(car_class) {
        if let (Some(vs), Some(ve)) = (ve_start, ve_end) {
            let ve_used_pct = ve_to_percent(vs) - ve_to_percent(ve);
            if ve_used_pct > 0.5 {
                let fuel_used_pct = if fs <= 1.05 && fe <= 1.05 {
                    fuel_used * 100.0
                } else {
                    fuel_used
                };
                let measured = fuel_used_pct / ve_used_pct;
                let recommended = (measured * 1.02).min(1.0);
                return Some(FuelRatioInfo::VeRatio {
                    measured,
                    recommended,
                    fuel_used_pct,
                    ve_used_pct,
                });
            }
        }
    }

    if laps_completed > 0 {
        let is_fraction = fs <= 1.05 && fe <= 1.05;
        let per_lap = fuel_used / (laps_completed as f64);
        return Some(FuelRatioInfo::PerLap {
            per_lap,
            is_fraction,
            laps: laps_completed,
        });
    }

    None
}

fn format_fuel_ratio_cell(info: Option<&FuelRatioInfo>) -> String {
    match info {
        Some(FuelRatioInfo::VeRatio { recommended, .. }) => format!("{:.2}", (recommended + 1e-9).min(1.0)),
        Some(FuelRatioInfo::PerLap {
            per_lap,
            is_fraction,
            ..
        }) => {
            if *is_fraction {
                format!("{:.1}%/L", per_lap * 100.0)
            } else {
                format!("{:.2}L/L", per_lap)
            }
        }
        None => "-".to_string(),
    }
}

fn format_fuel_ratio_tooltip(info: Option<&FuelRatioInfo>, car_class: &str) -> String {
    match info {
        Some(FuelRatioInfo::VeRatio {
            measured,
            recommended,
            fuel_used_pct,
            ve_used_pct,
        }) => format!(
            "Ideal Pit Fuel Ratio (for future races)\nMeasured Fuel/VE: {:.2} ({:.1}% fuel / {:.1}% VE)\nRecommended (+2% safety): {:.2}\nEst. Full 100% VE Stint: {:.0}% fuel tank",
            measured,
            fuel_used_pct,
            ve_used_pct,
            recommended,
            (recommended * 100.0).min(100.0)
        ),
        Some(FuelRatioInfo::PerLap {
            per_lap,
            is_fraction,
            laps,
        }) => {
            if *is_fraction {
                let pct = per_lap * 100.0;
                format!(
                    "Non-VE Class Fuel Burn ({} laps)\nPer Lap: {:.2}% tank\n10 Laps: {:.0}%  |  20 Laps: {:.0}%",
                    laps,
                    pct,
                    (pct * 10.0).min(100.0),
                    (pct * 20.0).min(100.0)
                )
            } else {
                format!(
                    "Non-VE Class Fuel Burn ({} laps)\nPer Lap: {:.2} L\n10 Laps: {:.1} L  |  20 Laps: {:.1} L",
                    laps,
                    per_lap,
                    per_lap * 10.0,
                    per_lap * 20.0
                )
            }
        }
        None => {
            if class_uses_ve(car_class) {
                "Requires both Fuel and VE start/end data to calculate ideal pit Fuel Ratio".to_string()
            } else {
                "Requires Fuel start/end and completed laps to calculate fuel burn per lap".to_string()
            }
        }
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
    page: Page,
    look: Look,
    logo: egui::TextureHandle,
    results_dir: String,
    driver_name: String,
    my_driver_name: String,
    search_filter: String,
    track_filter: String,
    session_filter: String,
    source_filter: String,
    class_filter: String,
    driver_filter: String,
    purple_overall_sectors: bool,
    split_by_session: bool,
    show_all_sessions: bool,
    live_capture_enabled: bool,
    live_enabled_flag: Arc<AtomicBool>,
    live_shared: Arc<Mutex<LiveApiSharedState>>,
    hidden_columns: HashSet<ColumnId>,
    sort_col: SortColumn,
    sort_asc: bool,
    files_parsed: usize,
    files_failed: usize,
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

        let default_path =
            r"C:\Program Files (x86)\Steam\steamapps\common\Le Mans Ultimate\UserData\Log\Results";
        let cfg = load_config_from(&config_path());
        let mut look = Look::default();
        if let Some(c) = cfg.colour.filter(|c| COLOURS.iter().any(|x| x.0 == c)) {
            look.colour = c;
        }
        if let Some(s) = cfg.text_size.filter(|s| TEXT_SIZES.iter().any(|x| x.0 == s)) {
            look.text_size = s;
        }
        load_fonts(&ctx);
        look.apply(&ctx);
        let picture = egui::ColorImage::from_rgba_unmultiplied([168, 168], include_bytes!(concat!(env!("OUT_DIR"), "/logo.rgba")));
        let logo = ctx.load_texture("logo", picture, egui::TextureOptions::LINEAR);
        let driver_overrides = load_driver_overrides_from(&overrides_path());

        let results_dir = cfg.results_dir.unwrap_or_else(|| default_path.to_string());
        let driver_name = cfg.driver_name.unwrap_or_default();
        let my_driver_name = cfg
            .my_driver_name
            .unwrap_or_else(|| "Luis Clement".to_string());
        let purple_overall_sectors = cfg.purple_overall_sectors.unwrap_or(true);
        let split_by_session = cfg.split_by_session.unwrap_or(true);
        let show_all_sessions = cfg.show_all_sessions.unwrap_or(false);
        let live_capture_enabled = cfg.live_capture_enabled.unwrap_or(true);
        let hidden_columns: HashSet<ColumnId> = cfg
            .hidden_columns
            .iter()
            .filter_map(|k| ColumnId::from_key(k))
            .filter(|&c| c != ColumnId::Track)
            .collect();

        let live_enabled_flag = Arc::new(AtomicBool::new(live_capture_enabled));
        let live_resources = load_live_resources_from(&live_resources_path());
        let live_shared = Arc::new(Mutex::new(LiveApiSharedState {
            connected: false,
            status_text: String::new(),
            dirty_resources: false,
            resources: live_resources,
            my_driver_name: my_driver_name.clone(),
        }));
        spawn_live_capture_thread(
            Arc::clone(&live_enabled_flag),
            Arc::clone(&live_shared),
            ctx.clone(),
        );

        let mut app = Self {
            page: if show_all_sessions { Page::Sessions } else { Page::Bests },
            look,
            logo,
            results_dir,
            driver_name,
            my_driver_name,
            search_filter: String::new(),
            track_filter: "All Tracks".to_string(),
            session_filter: "All Sessions".to_string(),
            source_filter: "All Sources".to_string(),
            class_filter: "All".to_string(),
            driver_filter: "All Drivers".to_string(),
            purple_overall_sectors,
            split_by_session,
            show_all_sessions,
            live_capture_enabled,
            live_enabled_flag,
            live_shared,
            hidden_columns,
            sort_col: SortColumn::Date,
            sort_asc: false,
            files_parsed: 0,
            files_failed: 0,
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
            &self.my_driver_name,
            self.purple_overall_sectors,
            self.split_by_session,
            self.show_all_sessions,
            self.live_capture_enabled,
            &self.hidden_columns,
            &self.look,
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
                let is_write = !matches!(event.kind, EventKind::Remove(_) | EventKind::Access(_));
                let is_xml = event.paths.iter().any(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|ext| ext.eq_ignore_ascii_case("xml"))
                        .unwrap_or(false)
                });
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
            self.status = "Results folder not found. Choose it on the Results folder page.".to_string();
            return;
        }

        let target_driver = self.driver_name.trim().to_lowercase();
        let mut all_sessions: Vec<SessionRecord> = Vec::new();
        let mut files_parsed = 0;
        let mut files_failed = 0;

        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let is_xml = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("xml"))
                    .unwrap_or(false);
                if is_xml {
                    match parse_xml_file(&path, &target_driver) {
                        Some(parsed) => {
                            files_parsed += 1;
                            all_sessions.extend(parsed);
                        }
                        None => {
                            files_failed += 1;
                        }
                    }
                }
            }
        }

        self.files_parsed = files_parsed;
        self.files_failed = files_failed;
        self.raw_sessions = all_sessions;
        self.rebuild_records();
    }

    fn rebuild_records(&mut self) {
        let mut bests: HashMap<String, PersonalBest> = HashMap::new();
        let mut all_list: Vec<PersonalBest> = Vec::new();
        let live_map = self
            .live_shared
            .lock()
            .map(|st| st.resources.clone())
            .unwrap_or_default();

        for (idx, s) in self.raw_sessions.iter().enumerate() {
            if !session_matches_filter(&s.session_type, &self.session_filter) {
                continue;
            }
            let is_comm = classify_is_community(
                s.is_server_community,
                &s.driver_name,
                &self.my_driver_name,
            );
            if !source_matches_filter(is_comm, &self.source_filter) {
                continue;
            }

            let track_pos = s.session_type == "Race" || s.session_type == "Qualy";
            let pos_val = if track_pos { s.position } else { None };
            let cpos_val = if track_pos { s.class_position } else { None };
            let live_key = normalize_live_key(&s.track, &s.session_type, &s.driver_name);
            let live_entry = live_map.get(&live_key);
            let eff_fuel_start = s.fuel_start.or_else(|| live_entry.and_then(|l| l.fuel_start));
            let eff_fuel_end = s.fuel_end.or_else(|| live_entry.and_then(|l| l.fuel_end));
            let eff_ve_start = s.ve_start.or_else(|| {
                if class_uses_ve(&s.car_class) {
                    live_entry.and_then(|l| l.ve_start)
                } else {
                    None
                }
            });
            let eff_ve_end = s.ve_end.or_else(|| {
                if class_uses_ve(&s.car_class) {
                    live_entry.and_then(|l| l.ve_end)
                } else {
                    None
                }
            });

            let race_finish = if s.session_type == "Race"
                && (s.position.is_some()
                    || s.class_position.is_some()
                    || !s.finish_status.is_empty())
            {
                Some(RaceFinish {
                    date: s.date.clone(),
                    position: s.position,
                    class_position: s.class_position,
                    grid_pos: s.grid_pos,
                    class_grid_pos: s.class_grid_pos,
                    finish_status: s.finish_status.clone(),
                    fuel_start: eff_fuel_start,
                    fuel_end: eff_fuel_end,
                    ve_start: eff_ve_start,
                    ve_end: eff_ve_end,
                })
            } else {
                None
            };

            if self.show_all_sessions {
                let row_key = format!(
                    "session|{}|{}|{}|{}",
                    s.source_file, s.session_type, s.driver_name, idx
                );
                all_list.push(PersonalBest {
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
                    is_community: is_comm,
                    server_name: s.server_name.clone(),
                    best_position: pos_val,
                    best_class_position: cpos_val,
                    race_finishes: race_finish.into_iter().collect(),
                    fuel_start: eff_fuel_start,
                    fuel_end: eff_fuel_end,
                    ve_start: eff_ve_start,
                    ve_end: eff_ve_end,
                    laps_completed: s.laps_completed,
                    date: s.date.clone(),
                    sessions_count: 1,
                });
                continue;
            }

            let row_key = if self.split_by_session {
                format!("{}|{}|{}|{}", s.track, s.car, s.session_type, s.driver_name)
            } else {
                format!("{}|{}|{}", s.track, s.car, s.driver_name)
            };

            bests
                .entry(row_key.clone())
                .and_modify(|existing| {
                    existing.sessions_count += 1;
                    let is_faster = match (s.best_lap_sec, existing.best_lap_sec) {
                        (Some(new_lap), Some(old_lap)) => new_lap < old_lap,
                        (Some(_), None) => true,
                        _ => false,
                    };
                    if is_faster {
                        existing.best_lap_sec = s.best_lap_sec;
                        existing.session_type = s.session_type.clone();
                        existing.is_community = is_comm;
                        existing.server_name = s.server_name.clone();
                        existing.date = s.date.clone();
                        existing.driver_name = s.driver_name.clone();
                        if eff_fuel_start.is_some() || eff_fuel_end.is_some() {
                            existing.fuel_start = eff_fuel_start;
                            existing.fuel_end = eff_fuel_end;
                            existing.laps_completed = s.laps_completed;
                        }
                        if eff_ve_start.is_some() || eff_ve_end.is_some() {
                            existing.ve_start = eff_ve_start;
                            existing.ve_end = eff_ve_end;
                        }
                    } else {
                        if existing.fuel_start.is_none() && eff_fuel_start.is_some() {
                            existing.fuel_start = eff_fuel_start;
                            existing.fuel_end = eff_fuel_end;
                            existing.laps_completed = s.laps_completed;
                        }
                        if existing.ve_start.is_none() && eff_ve_start.is_some() {
                            existing.ve_start = eff_ve_start;
                            existing.ve_end = eff_ve_end;
                        }
                    }
                    update_min(&mut existing.best_s1, s.best_s1);
                    update_min(&mut existing.best_s2, s.best_s2);
                    update_min(&mut existing.best_s3, s.best_s3);
                    update_min_u32(&mut existing.best_position, pos_val);
                    update_min_u32(&mut existing.best_class_position, cpos_val);
                    if let Some(rf) = race_finish.clone() {
                        existing.race_finishes.push(rf);
                    }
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
                    is_community: is_comm,
                    server_name: s.server_name.clone(),
                    best_position: pos_val,
                    best_class_position: cpos_val,
                    race_finishes: race_finish.into_iter().collect(),
                    fuel_start: eff_fuel_start,
                    fuel_end: eff_fuel_end,
                    ve_start: eff_ve_start,
                    ve_end: eff_ve_end,
                    laps_completed: s.laps_completed,
                    date: s.date.clone(),
                    sessions_count: 1,
                });
        }

        let mut list: Vec<PersonalBest> = if self.show_all_sessions {
            all_list
        } else {
            bests.into_values().collect()
        };
        for rec in &mut list {
            rec.race_finishes.sort_by(|a, b| b.date.cmp(&a.date));
        }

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

        let fail_note = if self.files_failed > 0 {
            format!("  •  {} unreadable", self.files_failed)
        } else {
            String::new()
        };
        let mode_note = if self.show_all_sessions {
            "All Sessions"
        } else {
            "Personal Bests"
        };
        self.status = format!(
            "Read {} files with {} sessions{}. {} rows ({}).",
            self.files_parsed,
            self.raw_sessions.len(),
            fail_note,
            list.len(),
            mode_note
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
                    let la = a.best_lap_sec.unwrap_or(f64::INFINITY);
                    let lb = b.best_lap_sec.unwrap_or(f64::INFINITY);
                    let ord = a.track.cmp(&b.track).then(la.total_cmp(&lb));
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
                    let la = a.best_lap_sec.unwrap_or(f64::INFINITY);
                    let lb = b.best_lap_sec.unwrap_or(f64::INFINITY);
                    let ord = la.total_cmp(&lb).then(a.track.cmp(&b.track));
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
            SortColumn::Pos => {
                self.records.sort_by(|a, b| {
                    let pa = a.best_class_position.or(a.best_position).unwrap_or(u32::MAX);
                    let pb = b.best_class_position.or(b.best_position).unwrap_or(u32::MAX);
                    let ord = pa
                        .cmp(&pb)
                        .then(a.best_position.unwrap_or(u32::MAX).cmp(&b.best_position.unwrap_or(u32::MAX)))
                        .then(a.track.cmp(&b.track));
                    if asc { ord } else { ord.reverse() }
                });
            }
            SortColumn::FuelRatio => {
                self.records.sort_by(|a, b| {
                    let ra = match compute_fuel_ratio(
                        &a.car_class,
                        a.fuel_start,
                        a.fuel_end,
                        a.ve_start,
                        a.ve_end,
                        a.laps_completed,
                    ) {
                        Some(FuelRatioInfo::VeRatio { recommended, .. }) => recommended,
                        Some(FuelRatioInfo::PerLap { per_lap, .. }) => per_lap,
                        None => f64::INFINITY,
                    };
                    let rb = match compute_fuel_ratio(
                        &b.car_class,
                        b.fuel_start,
                        b.fuel_end,
                        b.ve_start,
                        b.ve_end,
                        b.laps_completed,
                    ) {
                        Some(FuelRatioInfo::VeRatio { recommended, .. }) => recommended,
                        Some(FuelRatioInfo::PerLap { per_lap, .. }) => per_lap,
                        None => f64::INFINITY,
                    };
                    let ord = ra.total_cmp(&rb).then(a.track.cmp(&b.track));
                    if asc { ord } else { ord.reverse() }
                });
            }
            SortColumn::Source => {
                self.records.sort_by(|a, b| {
                    let la = a.best_lap_sec.unwrap_or(f64::INFINITY);
                    let lb = b.best_lap_sec.unwrap_or(f64::INFINITY);
                    let ord = b
                        .is_community
                        .cmp(&a.is_community)
                        .then(a.track.cmp(&b.track))
                        .then(la.total_cmp(&lb));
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
                "Track,Car,Class,Driver,Best Lap,Ref Time,Delta (s),Theoretical,Best S1,Best S2,Best S3,Session,Best Pos,Class Pos,Race History,Fuel Start,Fuel End,VE Start,VE End,Ideal Fuel Ratio,Source,Date / Time,Runs\n",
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
                let pos_str = rec.best_position.map(|p| format!("P{}", p)).unwrap_or_default();
                let cpos_str = rec
                    .best_class_position
                    .map(|p| format!("P{}", p))
                    .unwrap_or_default();
                let history_str = rec
                    .race_finishes
                    .iter()
                    .map(|rf| format!("{}: {}", rf.date, format_position(rf.position, rf.class_position)))
                    .collect::<Vec<_>>()
                    .join(" ; ");
                let fuel_start_str = rec
                    .fuel_start
                    .map(format_fuel_detailed)
                    .unwrap_or_default();
                let fuel_end_str = rec
                    .fuel_end
                    .map(format_fuel_detailed)
                    .unwrap_or_default();
                let ve_start_str = rec
                    .ve_start
                    .map(format_ve_detailed)
                    .unwrap_or_default();
                let ve_end_str = rec
                    .ve_end
                    .map(format_ve_detailed)
                    .unwrap_or_default();
                let ratio_info = compute_fuel_ratio(
                    &rec.car_class,
                    rec.fuel_start,
                    rec.fuel_end,
                    rec.ve_start,
                    rec.ve_end,
                    rec.laps_completed,
                );
                let ratio_str = if ratio_info.is_some() {
                    format_fuel_ratio_cell(ratio_info.as_ref())
                } else {
                    String::new()
                };
                let line = format!(
                    "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                    escape_csv(&rec.track),
                    escape_csv(&rec.car),
                    escape_csv(&rec.car_class),
                    escape_csv(drv),
                    rec.best_lap_sec.map(format_lap_time).unwrap_or_default(),
                    ref_str,
                    delta_str,
                    theo,
                    format_sector_csv(rec.best_s1),
                    format_sector_csv(rec.best_s2),
                    format_sector_csv(rec.best_s3),
                    escape_csv(&rec.session_type),
                    pos_str,
                    cpos_str,
                    escape_csv(&history_str),
                    escape_csv(&fuel_start_str),
                    escape_csv(&fuel_end_str),
                    escape_csv(&ve_start_str),
                    escape_csv(&ve_end_str),
                    escape_csv(&ratio_str),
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

/// Escapes bare '&' characters that aren't valid XML entities so online lobby
/// server names, chat messages, or driver names never abort XML parsing.
fn sanitize_xml_lossy(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            let rest = &text[i..];
            let is_valid_entity = rest.starts_with("&amp;")
                || rest.starts_with("&lt;")
                || rest.starts_with("&gt;")
                || rest.starts_with("&quot;")
                || rest.starts_with("&apos;")
                || (rest.starts_with("&#")
                    && rest[2..rest.len().min(10)].contains(';'));
            if is_valid_entity {
                out.push('&');
            } else {
                out.push_str("&amp;");
            }
            i += 1;
        } else {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn parse_xml_file(path: &PathBuf, target_driver: &str) -> Option<Vec<SessionRecord>> {
    let raw = fs::read(path).ok()?;
    let filename = path.file_name()?.to_string_lossy().to_string();
    let sanitized = sanitize_xml_lossy(&raw);
    Some(parse_xml_str(&sanitized, &filename, target_driver))
}

fn parse_xml_str(xml_content: &str, filename: &str, target_driver: &str) -> Vec<SessionRecord> {
    let mut reader = Reader::from_str(xml_content);
    reader.config_mut().trim_text(true);
    reader.config_mut().check_end_names = false;

    let mut date = extract_date_time_from_filename(filename);
    let fallback_session = session_type_from_filename(filename).to_string();

    let mut buf = Vec::new();
    let mut current_tag = String::new();
    let mut current_session_type = fallback_session;
    let mut track = String::new();
    let mut is_dedicated = false;
    let mut is_multiplayer = false;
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
    let mut d_position: Option<u32> = None;
    let mut d_class_position: Option<u32> = None;
    let mut d_grid_pos: Option<u32> = None;
    let mut d_class_grid_pos: Option<u32> = None;
    let mut d_finish_status = String::new();
    let mut d_first_lap_fuel: Option<f64> = None;
    let mut d_first_lap_fuel_used: Option<f64> = None;
    let mut d_last_lap_fuel: Option<f64> = None;
    let mut d_any_nonzero_fuel = false;
    let mut d_first_lap_ve: Option<f64> = None;
    let mut d_first_lap_ve_used: Option<f64> = None;
    let mut d_last_lap_ve: Option<f64> = None;
    let mut d_any_nonzero_ve = false;
    let mut d_laps_completed: u32 = 0;
    let mut d_lap_tag_count: u32 = 0;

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
                    d_position = None;
                    d_class_position = None;
                    d_grid_pos = None;
                    d_class_grid_pos = None;
                    d_finish_status.clear();
                    d_first_lap_fuel = None;
                    d_first_lap_fuel_used = None;
                    d_last_lap_fuel = None;
                    d_any_nonzero_fuel = false;
                    d_first_lap_ve = None;
                    d_first_lap_ve_used = None;
                    d_last_lap_ve = None;
                    d_any_nonzero_ve = false;
                    d_laps_completed = 0;
                    d_lap_tag_count = 0;
                } else if in_driver && tag == "Lap" {
                    d_lap_tag_count += 1;
                    lap_s1 = None;
                    lap_s2 = None;
                    lap_s3 = None;
                    let mut lap_fuel: Option<f64> = None;
                    let mut lap_fuel_used: Option<f64> = None;
                    let mut lap_ve: Option<f64> = None;
                    let mut lap_ve_used: Option<f64> = None;
                    for attr in e.attributes().flatten() {
                        if let Ok(val) = attr.unescape_value() {
                            if let Ok(num) = val.parse::<f64>() {
                                match attr.key.as_ref() {
                                    b"s1" => lap_s1 = Some(num),
                                    b"s2" => lap_s2 = Some(num),
                                    b"s3" => lap_s3 = Some(num),
                                    b"fuel" | b"Fuel" if num >= 0.0 => lap_fuel = Some(num),
                                    b"fuelUsed" | b"fuelused" | b"FuelUsed" if num >= 0.0 => {
                                        lap_fuel_used = Some(num)
                                    }
                                    b"ve" | b"VE" | b"virtualEnergy" if num >= 0.0 => {
                                        lap_ve = Some(num)
                                    }
                                    b"veUsed" | b"veused" | b"VeUsed" | b"VEUsed"
                                    | b"virtualEnergyUsed"
                                        if num >= 0.0 =>
                                    {
                                        lap_ve_used = Some(num)
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    if let Some(f) = lap_fuel {
                        if f > 0.0001 || lap_fuel_used.unwrap_or(0.0) > 0.0001 {
                            d_any_nonzero_fuel = true;
                        }
                        if d_first_lap_fuel.is_none() {
                            d_first_lap_fuel = Some(f);
                            d_first_lap_fuel_used = lap_fuel_used;
                        }
                        d_last_lap_fuel = Some(f);
                    }
                    if let Some(v) = lap_ve {
                        if v > 0.0001 || lap_ve_used.unwrap_or(0.0) > 0.0001 {
                            d_any_nonzero_ve = true;
                        }
                        if d_first_lap_ve.is_none() {
                            d_first_lap_ve = Some(v);
                            d_first_lap_ve_used = lap_ve_used;
                        }
                        d_last_lap_ve = Some(v);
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
                    } else if current_tag == "Setting" {
                        if text.trim().eq_ignore_ascii_case("Multiplayer") {
                            is_multiplayer = true;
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
                        "Position" => d_position = text.trim().parse::<u32>().ok().filter(|&p| p > 0),
                        "ClassPosition" => {
                            d_class_position = text.trim().parse::<u32>().ok().filter(|&p| p > 0)
                        }
                        "GridPos" => d_grid_pos = text.trim().parse::<u32>().ok().filter(|&p| p > 0),
                        "ClassGridPos" => {
                            d_class_grid_pos = text.trim().parse::<u32>().ok().filter(|&p| p > 0)
                        }
                        "FinishStatus" => d_finish_status = text.trim().to_string(),
                        "Laps" => {
                            if let Ok(n) = text.trim().parse::<u32>() {
                                d_laps_completed = n;
                            }
                        }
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

                    let has_race_result = current_session_type == "Race"
                        && (d_position.is_some()
                            || d_class_position.is_some()
                            || !d_finish_status.is_empty());

                    if name_matches && (d_best_lap.is_some() || has_race_result) {
                        let (fuel_start, fuel_end) = if d_any_nonzero_fuel {
                            let start = d_first_lap_fuel.map(|f| {
                                let used = d_first_lap_fuel_used.unwrap_or(0.0).max(0.0);
                                let est = f + used;
                                if f <= 1.05 { est.min(1.0) } else { est }
                            });
                            (start, d_last_lap_fuel)
                        } else {
                            (None, None)
                        };
                        let (ve_start, ve_end) = if d_any_nonzero_ve && class_uses_ve(&d_class) {
                            let start = d_first_lap_ve.map(|v| {
                                let used = d_first_lap_ve_used.unwrap_or(0.0).max(0.0);
                                let est = v + used;
                                if v <= 1.05 { est.min(1.0) } else { est.min(100.0) }
                            });
                            (start, d_last_lap_ve)
                        } else {
                            (None, None)
                        };
                        results.push(SessionRecord {
                            source_file: filename.to_string(),
                            track: track.clone(),
                            car: d_car.clone(),
                            car_class: d_class.clone(),
                            driver_name: d_name.clone(),
                            best_lap_sec: d_best_lap,
                            best_s1: d_best_s1,
                            best_s2: d_best_s2,
                            best_s3: d_best_s3,
                            session_type: current_session_type.clone(),
                            is_server_community: is_dedicated
                                || is_multiplayer
                                || !server_name.is_empty(),
                            server_name: server_name.clone(),
                            position: d_position,
                            class_position: d_class_position,
                            grid_pos: d_grid_pos,
                            class_grid_pos: d_class_grid_pos,
                            finish_status: d_finish_status.clone(),
                            fuel_start,
                            fuel_end,
                            ve_start,
                            ve_end,
                            laps_completed: if d_laps_completed > 0 {
                                d_laps_completed
                            } else {
                                d_lap_tag_count
                            },
                            date: date.clone(),
                        });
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

    results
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Bests,
    Sessions,
    Folder,
    Live,
    Columns,
    Settings,
}

fn version() -> &'static str {
    let v = env!("CARGO_PKG_VERSION");
    v.strip_suffix(".0").unwrap_or(v)
}

fn open_folder(path: &Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

/// "Name: value" in the line on top
fn fact(ui: &mut egui::Ui, look: &Look, name: &str, value: &str, colour: egui::Color32) {
    ui.spacing_mut().item_spacing.x = 4.0;
    ui.label(egui::RichText::new(format!("{name}:")).color(TEXT_MUTED));
    ui.label(egui::RichText::new(value).font(look.strong(15.0)).color(colour));
    ui.add_space(12.0);
}

/// A list to choose from, with its name above it. True when something else was chosen.
fn filter_box(ui: &mut egui::Ui, name: &str, width: f32, chosen: &mut String, options: &[String]) -> bool {
    let before = chosen.clone();
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.set_width(width);
        ui.label(egui::RichText::new(name).small().color(TEXT_MUTED));
        egui::ComboBox::from_id_salt(name).width(width).truncate().selected_text(chosen.as_str()).show_ui(ui, |ui| {
            for o in options {
                ui.selectable_value(chosen, o.clone(), o);
            }
        });
    });
    *chosen != before
}

impl LmuPbApp {
    fn top(&self, ctx: &egui::Context, live: &(bool, String)) {
        let rows = self.filtered_records();
        let tracks = rows.iter().map(|r| r.track.as_str()).collect::<HashSet<_>>().len();
        let runs: u32 = rows.iter().map(|r| r.sessions_count).sum();
        let deltas: Vec<f64> = rows.iter().filter_map(|r| r.ref_delta()).collect();

        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(18.0, 12.0)))
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new((self.logo.id(), egui::vec2(56.0, 56.0))));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("LCRacing").font(self.look.strong(27.0)).color(INK));
                            ui.label(egui::RichText::new("LMU Result Tracker").font(self.look.brand(27.0)).color(BRAND));
                            ui.label(egui::RichText::new(format!("v{}", version())).color(TEXT_MUTED));
                        });
                        ui.horizontal_wrapped(|ui| {
                            if self.watching {
                                let text = format!("{} files, new ones are added by themselves", self.files_parsed);
                                fact(ui, &self.look, "Results", &text, INK);
                            } else {
                                fact(ui, &self.look, "Results", "folder not found", ACCENT_RED);
                            }
                            let live_text = match (self.live_capture_enabled, live.0) {
                                (false, _) => "off",
                                (_, false) => "waiting for the game",
                                _ => live.1.as_str(),
                            };
                            fact(ui, &self.look, "Live capture", live_text, INK);
                            fact(ui, &self.look, "Shown", &format!("{} rows, {} tracks, {} runs", rows.len(), tracks, runs), INK);
                            if !deltas.is_empty() {
                                let avg = deltas.iter().sum::<f64>() / deltas.len() as f64;
                                fact(ui, &self.look, "Against the reference", &format!("{avg:+.3} s on average"), INK);
                            }
                        });
                    });
                });
            });
    }

    fn menu(&mut self, ctx: &egui::Context) {
        let margin = egui::Margin { left: 18.0, right: 10.0, top: 0.0, bottom: 4.0 };
        egui::SidePanel::left("menu")
            .resizable(false)
            .exact_width(200.0 * self.look.scale())
            .frame(egui::Frame::none().fill(BG).inner_margin(margin))
            .show(ctx, |ui| {
                let mut go = None;
                ui.spacing_mut().item_spacing.y = 4.0;
                egui::TopBottomPanel::bottom("pinned")
                    .frame(egui::Frame::none())
                    .show_separator_line(false)
                    .show_inside(ui, |ui| {
                        if nav(ui, &self.look, "settings", "Settings", self.page == Page::Settings) {
                            go = Some(Page::Settings);
                        }
                    });
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (title, pages) in [
                        ("Results", &[(Page::Bests, "trophy", "Personal bests"), (Page::Sessions, "flag", "All sessions")][..]),
                        ("Set up", &[(Page::Folder, "folder", "Results folder"), (Page::Live, "live", "Live capture"), (Page::Columns, "table", "Columns")][..]),
                    ] {
                        group(ui, &self.look, title);
                        for &(page, pic, name) in pages {
                            if nav(ui, &self.look, pic, name, self.page == page) {
                                go = Some(page);
                            }
                        }
                    }
                });
                if let Some(page) = go {
                    self.open(page);
                }
            });
    }

    fn open(&mut self, page: Page) {
        self.page = page;
        let all = page == Page::Sessions;
        if (all || page == Page::Bests) && self.show_all_sessions != all {
            self.show_all_sessions = all;
            self.save_config();
            self.rebuild_records();
        }
    }

    fn bottom(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("bottom")
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(18.0, 10.0)))
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if main_button(ui, &self.look, "Read results again").clicked() {
                        self.rescan(ctx);
                    }
                    if ui.button("Save as CSV").on_hover_text("The rows in the table, for a spreadsheet").clicked() {
                        self.export_csv();
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&self.status).color(TEXT_MUTED)).truncate());
                    });
                });
            });
    }

    fn rescan(&mut self, ctx: &egui::Context) {
        self.save_config();
        self.scan_logs();
        self.start_watching(ctx.clone());
    }

    fn page_results(&mut self, ui: &mut egui::Ui) {
        let look = self.look.clone();
        let (title, intro) = if self.show_all_sessions {
            ("All sessions", "Every session on its own row, also the ones slower than your best.")
        } else {
            ("Personal bests", "The best lap for each track, car and driver.")
        };
        heading(ui, &look, title, intro);

        let mut changed = false;
        card(ui, &look, "", |ui| {
            let width = ((ui.available_width() - 40.0) / 6.0).floor();
            let list = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            ui.horizontal(|ui| {
                filter_box(ui, "Track", width, &mut self.track_filter, &self.tracks);
                let kinds = list(&["All Sessions", "Training / Practice", "Qualy", "Race", "Warmup"]);
                changed |= filter_box(ui, "Session", width, &mut self.session_filter, &kinds);
                let from = list(&["All Sources", "Community", "Local"]);
                changed |= filter_box(ui, "Online or local", width, &mut self.source_filter, &from);
                filter_box(ui, "Class", width, &mut self.class_filter, &self.classes);
                filter_box(ui, "Driver", width, &mut self.driver_filter, &self.drivers);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.set_width(width);
                    ui.label(egui::RichText::new("Search").small().color(TEXT_MUTED));
                    ui.add(egui::TextEdit::singleline(&mut self.search_filter).hint_text("Track, car, driver").margin(egui::vec2(10.0, 6.0)).desired_width(width));
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                if !self.show_all_sessions && switch(ui, &look, &mut self.split_by_session, "Practice, qualifying and race apart") {
                    changed = true;
                    self.save_config();
                }
                if switch(ui, &look, &mut self.purple_overall_sectors, "Best sectors of the track in purple") {
                    self.save_config();
                }
            });
        });
        if changed {
            self.rebuild_records();
        }

        let mut clicked_sort: Option<SortColumn> = None;
        let mut edited_driver: Option<(String, String)> = None;
        egui::Frame::none().fill(CARD).rounding(egui::Rounding::same(9.0)).inner_margin(egui::Margin::symmetric(12.0, 8.0)).show(ui, |ui| {
            egui::ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
                ui.push_id(&self.look.text_size, |ui| self.table(ui, &mut clicked_sort, &mut edited_driver));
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

    fn table(&self, ui: &mut egui::Ui, clicked_sort: &mut Option<SortColumn>, edited_driver: &mut Option<(String, String)>) {
        let k = self.look.scale();
                let filtered = self.filtered_records();
                let visible_cols: Vec<ColumnId> = ColumnId::ALL
                    .iter()
                    .copied()
                    .filter(|c| !self.hidden_columns.contains(c))
                    .collect();

                let mut table = TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center));

                for (i, &col_id) in visible_cols.iter().enumerate() {
                    if i + 1 == visible_cols.len() {
                        table = table.column(Column::remainder().at_least(48.0));
                    } else {
                        table = table.column(col_id.column_spec(1.12 * k));
                    }
                }

                table
                    .header(32.0 * k, |mut header| {
                        for &col_id in &visible_cols {
                            header.col(|ui| match col_id {
                                ColumnId::Track => {
                                    let lbl = sort_header_label(
                                        "Track",
                                        self.sort_col == SortColumn::Track,
                                        self.sort_asc,
                                    );
                                    if ui.add(egui::Button::new(egui::RichText::new(lbl).strong()).frame(false)).clicked() {
                                        *clicked_sort = Some(SortColumn::Track);
                                    }
                                }
                                ColumnId::Car => {
                                    ui.strong("Car");
                                }
                                ColumnId::Class => {
                                    ui.strong("Class");
                                }
                                ColumnId::Driver => {
                                    let lbl = sort_header_label(
                                        "Driver",
                                        self.sort_col == SortColumn::Driver,
                                        self.sort_asc,
                                    );
                                    if ui.add(egui::Button::new(egui::RichText::new(lbl).strong()).frame(false)).clicked() {
                                        *clicked_sort = Some(SortColumn::Driver);
                                    }
                                }
                                ColumnId::BestLap => {
                                    let lbl = sort_header_label(
                                        "Best Lap",
                                        self.sort_col == SortColumn::BestLap,
                                        self.sort_asc,
                                    );
                                    if ui.add(egui::Button::new(egui::RichText::new(lbl).strong()).frame(false)).clicked() {
                                        *clicked_sort = Some(SortColumn::BestLap);
                                    }
                                }
                                ColumnId::RefTime => {
                                    ui.strong("Ref Time");
                                }
                                ColumnId::VsRef => {
                                    let lbl = sort_header_label(
                                        "vs Ref",
                                        self.sort_col == SortColumn::Delta,
                                        self.sort_asc,
                                    );
                                    if ui.add(egui::Button::new(egui::RichText::new(lbl).strong()).frame(false)).clicked() {
                                        *clicked_sort = Some(SortColumn::Delta);
                                    }
                                }
                                ColumnId::Theoretical => {
                                    ui.strong("Theoretical");
                                }
                                ColumnId::S1 => {
                                    ui.strong("Best S1");
                                }
                                ColumnId::S2 => {
                                    ui.strong("Best S2");
                                }
                                ColumnId::S3 => {
                                    ui.strong("Best S3");
                                }
                                ColumnId::Session => {
                                    ui.strong("Session");
                                }
                                ColumnId::Pos => {
                                    let lbl = sort_header_label(
                                        "Pos",
                                        self.sort_col == SortColumn::Pos,
                                        self.sort_asc,
                                    );
                                    if ui.add(egui::Button::new(egui::RichText::new(lbl).strong()).frame(false)).clicked() {
                                        *clicked_sort = Some(SortColumn::Pos);
                                    }
                                }
                                ColumnId::Fuel => {
                                    ui.strong("Fuel").on_hover_text(
                                        "Qualy: Start fuel | Race: Start → End fuel (% of tank)",
                                    );
                                }
                                ColumnId::Ve => {
                                    ui.strong("VE").on_hover_text(
                                        "Virtual Energy (Hypercar / LMGT3) — Qualy: Start VE | Race: Start → End VE",
                                    );
                                }
                                ColumnId::FuelRatio => {
                                    let lbl = sort_header_label(
                                        "Fuel Ratio",
                                        self.sort_col == SortColumn::FuelRatio,
                                        self.sort_asc,
                                    );
                                    if ui.add(egui::Button::new(egui::RichText::new(lbl).strong()).frame(false))
                                        .on_hover_text(
                                            "Hypercar/LMGT3: Ideal pit Fuel Ratio (+2% safety) | LMP2/GTE: Fuel burn per lap",
                                        )
                                        .clicked()
                                    {
                                        *clicked_sort = Some(SortColumn::FuelRatio);
                                    }
                                }
                                ColumnId::Source => {
                                    let lbl = sort_header_label(
                                        "Source",
                                        self.sort_col == SortColumn::Source,
                                        self.sort_asc,
                                    );
                                    if ui.add(egui::Button::new(egui::RichText::new(lbl).strong()).frame(false)).clicked() {
                                        *clicked_sort = Some(SortColumn::Source);
                                    }
                                }
                                ColumnId::DateTime => {
                                    let lbl = sort_header_label(
                                        "Date / Time",
                                        self.sort_col == SortColumn::Date,
                                        self.sort_asc,
                                    );
                                    if ui.add(egui::Button::new(egui::RichText::new(lbl).strong()).frame(false)).clicked() {
                                        *clicked_sort = Some(SortColumn::Date);
                                    }
                                }
                                ColumnId::Runs => {
                                    ui.strong("Runs");
                                }
                            });
                        }
                    })
                    .body(|mut body| {
                        for rec in &filtered {
                            let overall = self
                                .track_overall_sectors
                                .get(&rec.track)
                                .copied()
                                .unwrap_or((None, None, None));

                            body.row(32.0 * k, |mut row| {
                                for &col_id in &visible_cols {
                                    row.col(|ui| match col_id {
                                        ColumnId::Track => {
                                            ui.label(egui::RichText::new(&rec.track).strong());
                                        }
                                        ColumnId::Car => {
                                            ui.label(&rec.car);
                                        }
                                        ColumnId::Class => {
                                            let col = class_badge_color(&rec.car_class);
                                            ui.label(
                                                egui::RichText::new(&rec.car_class)
                                                    .strong()
                                                    .color(col),
                                            );
                                        }
                                        ColumnId::Driver => {
                                            let mut drv = self
                                                .driver_overrides
                                                .get(&rec.row_key)
                                                .cloned()
                                                .unwrap_or_else(|| rec.driver_name.clone());
                                            let resp = ui.add(
                                                egui::TextEdit::singleline(&mut drv)
                                                    .desired_width(f32::INFINITY)
.margin(egui::vec2(8.0, 4.0))
                                                    .hint_text("Assign driver..."),
                                            );
                                            if resp.changed() {
                                                *edited_driver = Some((rec.row_key.clone(), drv));
                                            }
                                        }
                                        ColumnId::BestLap => match rec.best_lap_sec {
                                            Some(sec) => {
                                                ui.label(
                                                    egui::RichText::new(format_lap_time(sec))
                                                        .monospace()
                                                        .strong()
                                                        .color(ACCENT_GREEN),
                                                );
                                            }
                                            None => {
                                                ui.label(
                                                    egui::RichText::new("-")
                                                        .monospace()
                                                        .color(TEXT_MUTED),
                                                )
                                                .on_hover_text(
                                                    "No valid lap time recorded (e.g. DNF / cut laps)",
                                                );
                                            }
                                        },
                                        ColumnId::RefTime => {
                                            let text = rec
                                                .ref_time()
                                                .map(format_lap_time)
                                                .unwrap_or_else(|| "-".to_string());
                                            ui.label(
                                                egui::RichText::new(text)
                                                    .monospace()
                                                    .color(TEXT_MUTED),
                                            );
                                        }
                                        ColumnId::VsRef => {
                                            if let (Some(lap), Some(ref_t), Some(delta)) =
                                                (rec.best_lap_sec, rec.ref_time(), rec.ref_delta())
                                            {
                                                let pct = (lap / ref_t) * 100.0;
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
                                                .on_hover_text(format!(
                                                    "{:.2}% of community ref pace",
                                                    pct
                                                ));
                                            } else {
                                                ui.label(egui::RichText::new("-").color(TEXT_MUTED));
                                            }
                                        }
                                        ColumnId::Theoretical => {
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
                                        }
                                        ColumnId::S1 => {
                                            let is_purple = self.purple_overall_sectors
                                                && is_best_match(rec.best_s1, overall.0);
                                            let rt =
                                                egui::RichText::new(format_sector(rec.best_s1))
                                                    .monospace();
                                            ui.label(if is_purple {
                                                rt.strong().color(ACCENT_PURPLE)
                                            } else {
                                                rt
                                            });
                                        }
                                        ColumnId::S2 => {
                                            let is_purple = self.purple_overall_sectors
                                                && is_best_match(rec.best_s2, overall.1);
                                            let rt =
                                                egui::RichText::new(format_sector(rec.best_s2))
                                                    .monospace();
                                            ui.label(if is_purple {
                                                rt.strong().color(ACCENT_PURPLE)
                                            } else {
                                                rt
                                            });
                                        }
                                        ColumnId::S3 => {
                                            let is_purple = self.purple_overall_sectors
                                                && is_best_match(rec.best_s3, overall.2);
                                            let rt =
                                                egui::RichText::new(format_sector(rec.best_s3))
                                                    .monospace();
                                            ui.label(if is_purple {
                                                rt.strong().color(ACCENT_PURPLE)
                                            } else {
                                                rt
                                            });
                                        }
                                        ColumnId::Session => {
                                            let col = session_badge_color(&rec.session_type);
                                            ui.label(
                                                egui::RichText::new(&rec.session_type)
                                                    .strong()
                                                    .color(col),
                                            );
                                        }
                                        ColumnId::Pos => {
                                            let pos_str = format_position(
                                                rec.best_position,
                                                rec.best_class_position,
                                            );
                                            let rank =
                                                rec.best_class_position.or(rec.best_position);
                                            let pos_col = match rank {
                                                Some(1) => ACCENT_AMBER,
                                                Some(2) | Some(3) => ACCENT_GREEN,
                                                Some(_) => INK,
                                                None => TEXT_MUTED,
                                            };
                                            let lbl = ui.label(
                                                egui::RichText::new(pos_str)
                                                    .monospace()
                                                    .strong()
                                                    .color(pos_col),
                                            );
                                            let tip = format_race_history_tooltip(rec);
                                            if !tip.is_empty() {
                                                lbl.on_hover_text(tip);
                                            }
                                        }
                                        ColumnId::Fuel => {
                                            let fuel_str = format_fuel_cell(
                                                &rec.session_type,
                                                rec.fuel_start,
                                                rec.fuel_end,
                                            );
                                            let fuel_col = if rec.fuel_start.is_none()
                                                && rec.fuel_end.is_none()
                                            {
                                                TEXT_MUTED
                                            } else if rec.session_type == "Race" {
                                                match rec.fuel_end {
                                                    Some(e) if e <= 0.05 => ACCENT_RED,
                                                    _ => ACCENT_CYAN,
                                                }
                                            } else if rec.session_type == "Qualy" {
                                                ACCENT_AMBER
                                            } else {
                                                TEXT_MUTED
                                            };
                                            ui.label(
                                                egui::RichText::new(fuel_str)
                                                    .monospace()
                                                    .strong()
                                                    .color(fuel_col),
                                            )
                                            .on_hover_text(format_fuel_tooltip(rec));
                                        }
                                        ColumnId::Ve => {
                                            let ve_str = format_ve_cell(
                                                &rec.session_type,
                                                rec.ve_start,
                                                rec.ve_end,
                                            );
                                            let ve_col = if rec.ve_start.is_none()
                                                && rec.ve_end.is_none()
                                            {
                                                TEXT_MUTED
                                            } else if rec.session_type == "Race" {
                                                match rec.ve_end {
                                                    Some(e) if ve_to_percent(e) <= 5.0 => {
                                                        ACCENT_RED
                                                    }
                                                    _ => ACCENT_PURPLE,
                                                }
                                            } else if rec.session_type == "Qualy" {
                                                ACCENT_AMBER
                                            } else {
                                                TEXT_MUTED
                                            };
                                            ui.label(
                                                egui::RichText::new(ve_str)
                                                    .monospace()
                                                    .strong()
                                                    .color(ve_col),
                                            )
                                            .on_hover_text(format_ve_tooltip(rec));
                                        }
                                        ColumnId::FuelRatio => {
                                            let info = compute_fuel_ratio(
                                                &rec.car_class,
                                                rec.fuel_start,
                                                rec.fuel_end,
                                                rec.ve_start,
                                                rec.ve_end,
                                                rec.laps_completed,
                                            );
                                            let txt = format_fuel_ratio_cell(info.as_ref());
                                            let col = match info {
                                                Some(FuelRatioInfo::VeRatio { .. }) => ACCENT_GREEN,
                                                Some(FuelRatioInfo::PerLap { .. }) => ACCENT_CYAN,
                                                None => TEXT_MUTED,
                                            };
                                            ui.label(
                                                egui::RichText::new(txt)
                                                    .monospace()
                                                    .strong()
                                                    .color(col),
                                            )
                                            .on_hover_text(format_fuel_ratio_tooltip(
                                                info.as_ref(),
                                                &rec.car_class,
                                            ));
                                        }
                                        ColumnId::Source => {
                                            let (label, col, tip) = if rec.is_community {
                                                let tip_txt = if !rec.server_name.is_empty() {
                                                    format!("Server: {}", rec.server_name)
                                                } else if !is_my_driver(
                                                    &rec.driver_name,
                                                    &self.my_driver_name,
                                                ) {
                                                    format!(
                                                        "Other human driver (not {})",
                                                        self.my_driver_name.trim()
                                                    )
                                                } else {
                                                    "Online / Community Session".to_string()
                                                };
                                                ("Community", ACCENT_CYAN, tip_txt)
                                            } else {
                                                (
                                                    "Local",
                                                    TEXT_MUTED,
                                                    "Offline / Local Session".to_string(),
                                                )
                                            };
                                            ui.label(
                                                egui::RichText::new(label).strong().color(col),
                                            )
                                            .on_hover_text(tip);
                                        }
                                        ColumnId::DateTime => {
                                            ui.label(
                                                egui::RichText::new(&rec.date)
                                                    .monospace()
                                                    .color(TEXT_MUTED),
                                            );
                                        }
                                        ColumnId::Runs => {
                                            ui.label(rec.sessions_count.to_string());
                                        }
                                    });
                                }
                            });
                        }
                    });
    }

    fn page_folder(&mut self, ui: &mut egui::Ui) {
        let look = self.look.clone();
        let ctx = ui.ctx().clone();
        heading(ui, &look, "Results folder", "Where the game saves your results, and which ones are yours.");
        card(ui, &look, "Folder", |ui| {
            let path = ui.add(egui::TextEdit::singleline(&mut self.results_dir).margin(egui::vec2(10.0, 6.0)).desired_width(f32::INFINITY));
            if path.lost_focus() {
                self.rescan(&ctx);
            }
            ui.horizontal(|ui| {
                if ui.button("Choose folder").clicked() {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.results_dir = folder.display().to_string();
                        self.rescan(&ctx);
                    }
                }
                if ui.button("Open folder").clicked() {
                    open_folder(Path::new(&self.results_dir));
                }
            });
            dim(ui, r"In the game's own folder it's UserData\Log\Results.");
        });
        card(ui, &look, "Your name in the game", |ui| {
            let name = ui.add(egui::TextEdit::singleline(&mut self.my_driver_name).margin(egui::vec2(10.0, 6.0)).desired_width(320.0));
            if name.changed() {
                if let Ok(mut st) = self.live_shared.lock() {
                    st.my_driver_name = self.my_driver_name.clone();
                }
                self.rebuild_records();
            }
            if name.lost_focus() {
                self.save_config();
            }
            dim(ui, "Everybody else is marked as Community.");
        });
        card(ui, &look, "Only read the results of", |ui| {
            let only = ui.add(egui::TextEdit::singleline(&mut self.driver_name).hint_text("Everybody").margin(egui::vec2(10.0, 6.0)).desired_width(320.0));
            if only.lost_focus() {
                self.rescan(&ctx);
            }
            dim(ui, "Leave it empty to see all the people you raced with.");
        });
    }

    fn page_live(&mut self, ui: &mut egui::Ui, live: &(bool, String)) {
        let look = self.look.clone();
        heading(ui, &look, "Live capture", "Fuel and virtual energy of your online races.");
        card(ui, &look, "", |ui| {
            if switch(ui, &look, &mut self.live_capture_enabled, "Ask the game while you drive") {
                self.live_enabled_flag.store(self.live_capture_enabled, Ordering::Relaxed);
                self.save_config();
            }
            dim(ui, "Result files of online races don't say how much fuel you used. With this on, the app asks the game every 2 seconds while it runs, and adds it to your results. Nothing leaves this PC.");
        });
        card(ui, &look, "Right now", |ui| {
            let text = match (self.live_capture_enabled, live.0) {
                (false, _) => "Off",
                (_, false) => "Waiting for the game",
                _ => live.1.as_str(),
            };
            ui.label(text);
        });
    }

    fn page_columns(&mut self, ui: &mut egui::Ui) {
        let look = self.look.clone();
        heading(ui, &look, "Columns", "What the tables show.");
        card(ui, &look, "", |ui| {
            ui.horizontal(|ui| {
                if ui.button("Show all").clicked() {
                    self.hidden_columns.clear();
                    self.save_config();
                }
                if ui.button("Only what matters in a race").clicked() {
                    self.hidden_columns = [ColumnId::RefTime, ColumnId::Theoretical, ColumnId::S1, ColumnId::S2, ColumnId::S3, ColumnId::Runs].into();
                    self.save_config();
                }
            });
            ui.add_space(4.0);
            ui.columns(3, |cols| {
                let choices: Vec<ColumnId> = ColumnId::ALL.iter().copied().filter(|&c| c != ColumnId::Track).collect();
                let each = choices.len().div_ceil(3);
                for (i, &id) in choices.iter().enumerate() {
                    let mut on = !self.hidden_columns.contains(&id);
                    if switch(&mut cols[i / each], &look, &mut on, id.label()) {
                        if on {
                            self.hidden_columns.remove(&id);
                        } else {
                            self.hidden_columns.insert(id);
                        }
                        self.save_config();
                    }
                }
            });
        });
    }

    fn page_settings(&mut self, ui: &mut egui::Ui) {
        let before = self.look.clone();
        let look = before.clone();
        heading(ui, &look, "Settings", "For LCRacing LMU Result Tracker itself.");
        card(ui, &look, "Colour", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (key, name, colour) in COLOURS {
                    if choice(ui, &look, name, Some(colour), look.colour == key) {
                        self.look.colour = key.into();
                    }
                }
            });
            dim(ui, "For the buttons, switches and the chosen page. The times in the table keep their own colours.");
        });
        card(ui, &look, "Text size", |ui| {
            ui.horizontal(|ui| {
                for (key, name, _) in TEXT_SIZES {
                    if choice(ui, &look, name, None, look.text_size == key) {
                        self.look.text_size = key.into();
                    }
                }
            });
        });
        card(ui, &look, "Folders", |ui| {
            ui.horizontal(|ui| {
                if ui.button("Open results folder").clicked() {
                    open_folder(Path::new(&self.results_dir));
                }
                if ui.button("Open settings folder").clicked() {
                    open_folder(&config_dir());
                }
            });
            dim(ui, "The names you gave drivers and the fuel from live capture are in the settings folder.");
        });
        card(ui, &look, &format!("LCRacing LMU Result Tracker v{}", version()), |ui| dim(ui, "Your choices are saved right away."));
        if self.look != before {
            self.look.apply(ui.ctx());
            self.save_config();
        }
    }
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

        let (live, live_dirty) = self
            .live_shared
            .lock()
            .map(|mut st| ((st.connected, st.status_text.clone()), std::mem::take(&mut st.dirty_resources)))
            .unwrap_or_default();
        if live_dirty {
            self.rebuild_records();
        }

        self.top(ctx, &live);
        self.bottom(ctx);
        self.menu(ctx);
        let margin = egui::Margin { left: 16.0, right: 18.0, top: 0.0, bottom: 0.0 };
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG).inner_margin(margin)).show(ctx, |ui| {
            if matches!(self.page, Page::Bests | Page::Sessions) {
                return self.page_results(ui);
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(900.0);
                match self.page {
                    Page::Folder => self.page_folder(ui),
                    Page::Live => self.page_live(ui, &live),
                    Page::Columns => self.page_columns(ui),
                    _ => self.page_settings(ui),
                }
            });
        });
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
            .with_inner_size([1600.0, 900.0])
            .with_min_inner_size([900.0, 560.0])
            .with_icon(std::sync::Arc::new(load_app_icon())),
        ..Default::default()
    };
    eframe::run_native(
        "LCRacing LMU Result Tracker",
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
        let mut hidden = HashSet::new();
        hidden.insert(ColumnId::RefTime);
        hidden.insert(ColumnId::S1);
        save_config_to(&tmp_cfg, r"I:\LMU\Results", "", "Luis Clement", true, true, true, true, &hidden, &Look { colour: "green".into(), text_size: "large".into() });
        let loaded = load_config_from(&tmp_cfg);
        let _ = fs::remove_file(&tmp_cfg);
        assert_eq!(loaded.results_dir.as_deref(), Some(r"I:\LMU\Results"));
        assert_eq!(loaded.driver_name.as_deref(), Some(""));
        assert_eq!(loaded.my_driver_name.as_deref(), Some("Luis Clement"));
        assert_eq!(loaded.purple_overall_sectors, Some(true));
        assert_eq!(loaded.split_by_session, Some(true));
        assert_eq!(loaded.colour.as_deref(), Some("green"));
        assert_eq!(loaded.text_size.as_deref(), Some("large"));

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
                best_lap_sec: Some(139.5),
                best_s1: None,
                best_s2: None,
                best_s3: None,
                session_type: "Race".to_string(),
                is_community: true,
                server_name: "LMU Daily Race".to_string(),
                best_position: Some(4),
                best_class_position: Some(2),
                race_finishes: Vec::new(),
                fuel_start: None,
                fuel_end: None,
                ve_start: None,
                ve_end: None,
                laps_completed: 5,
                date: "2026-12-23 18:45".to_string(),
                sessions_count: 1,
            },
            PersonalBest {
                row_key: "Monza|Ferrari 296 LMGT3|Training".to_string(),
                track: "Monza".to_string(),
                car: "Ferrari 296 LMGT3".to_string(),
                car_class: "LMGT3".to_string(),
                driver_name: "Luis Clement".to_string(),
                best_lap_sec: Some(108.2),
                best_s1: None,
                best_s2: None,
                best_s3: None,
                session_type: "Training".to_string(),
                is_community: false,
                server_name: String::new(),
                best_position: None,
                best_class_position: None,
                race_finishes: Vec::new(),
                fuel_start: None,
                fuel_end: None,
                ve_start: None,
                ve_end: None,
                laps_completed: 5,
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

    #[test]
    fn test_community_tagging_for_other_drivers() {
        assert!(!classify_is_community(false, "Luis Clement", "Luis Clement"));
        assert!(classify_is_community(true, "Luis Clement", "Luis Clement"));
        assert!(classify_is_community(false, "Max Verstappen", "Luis Clement"));
    }

    #[test]
    fn test_format_position() {
        assert_eq!(format_position(Some(1), Some(1)), "P1");
        assert_eq!(format_position(Some(12), Some(3)), "P12 (C3)");
        assert_eq!(format_position(None, None), "-");
    }

    #[test]
    fn test_xml_sanitizer_and_dnf_race_capture() {
        let raw_xml = b"<rFactorXML><RaceResults>            <TrackCourse>Autodromo Nazionale Monza</TrackCourse>            <ServerName>Fast & Furious GT3</ServerName>            <Setting>Multiplayer</Setting>            <Race>              <TimeString>2026/12/25 16:45:00</TimeString>              <Driver>                <Name>Luis Clement</Name>                <CarType>McLaren 720S LMGT3 Evo</CarType>                <CarClass>GT3</CarClass>                <isPlayer>1</isPlayer>                <Position>8</Position>                <ClassPosition>4</ClassPosition>                <GridPos>10</GridPos>                <FinishStatus>Finished Normally</FinishStatus>              </Driver>            </Race>            </RaceResults></rFactorXML>";

        let sanitized = sanitize_xml_lossy(raw_xml);
        let parsed = parse_xml_str(&sanitized, "2026_12_25_16_45_00-12R1.xml", "luis clement");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].track, "Autodromo Nazionale Monza");
        assert_eq!(parsed[0].session_type, "Race");
        assert!(parsed[0].is_server_community);
        assert_eq!(parsed[0].position, Some(8));
        assert_eq!(parsed[0].class_position, Some(4));
        assert_eq!(parsed[0].best_lap_sec, None);
    }

    #[test]
    fn test_fuel_parsing_qualy_and_race() {
        let qualy_xml = r#"<rFactorXML><RaceResults>
            <TrackCourse>Autodromo Nazionale Monza</TrackCourse>
            <Qualify>
              <Driver>
                <Name>Luis Clement</Name>
                <CarType>McLaren 720S LMGT3 Evo</CarType>
                <CarClass>GT3</CarClass>
                <isPlayer>1</isPlayer>
                <Lap num="1" fuel="0.160" fuelUsed="0.020" s1="38.1" s2="39.0" s3="38.5">115.600</Lap>
                <Lap num="2" fuel="0.140" fuelUsed="0.020" s1="37.9" s2="38.9" s3="38.4">115.200</Lap>
              </Driver>
            </Qualify>
        </RaceResults></rFactorXML>"#;

        let q = parse_xml_str(qualy_xml, "2026_12_26_10_00_00-01Q1.xml", "luis clement");
        assert_eq!(q.len(), 1);
        assert_eq!(format_fuel_cell(&q[0].session_type, q[0].fuel_start, q[0].fuel_end), "18%");

        let race_xml = r#"<rFactorXML><RaceResults>
            <TrackCourse>Autodromo Nazionale Monza</TrackCourse>
            <Race>
              <Driver>
                <Name>Luis Clement</Name>
                <CarType>McLaren 720S LMGT3 Evo</CarType>
                <CarClass>GT3</CarClass>
                <isPlayer>1</isPlayer>
                <Position>5</Position>
                <Lap num="1" fuel="0.580" fuelUsed="0.040" s1="38.5" s2="39.5" s3="38.8">116.800</Lap>
                <Lap num="15" fuel="0.080" fuelUsed="0.035" s1="38.1" s2="39.1" s3="38.5">115.700</Lap>
              </Driver>
            </Race>
        </RaceResults></rFactorXML>"#;

        let r = parse_xml_str(race_xml, "2026_12_26_10_30_00-01R1.xml", "luis clement");
        assert_eq!(r.len(), 1);
        assert_eq!(format_fuel_cell(&r[0].session_type, r[0].fuel_start, r[0].fuel_end), "62%→8%");
    }

    #[test]
    fn test_ve_parsing_hypercar_and_lmgt3() {
        let hyp_race_xml = r#"<rFactorXML><RaceResults>
            <TrackCourse>Circuit de Spa-Francorchamps</TrackCourse>
            <Race>
              <Driver>
                <Name>Luis Clement</Name>
                <CarType>Ferrari 499P</CarType>
                <CarClass>Hypercar</CarClass>
                <isPlayer>1</isPlayer>
                <Position>2</Position>
                <Lap num="1" fuel="0.720" fuelUsed="0.050" ve="0.930" veUsed="0.070" s1="40.0" s2="50.0" s3="33.0">123.000</Lap>
                <Lap num="12" fuel="0.140" fuelUsed="0.048" ve="0.040" veUsed="0.068" s1="39.8" s2="49.5" s3="32.7">122.000</Lap>
              </Driver>
            </Race>
        </RaceResults></rFactorXML>"#;

        let hr = parse_xml_str(hyp_race_xml, "2026_12_26_11_00_00-01R1.xml", "luis clement");
        assert_eq!(hr.len(), 1);
        assert_eq!(format_fuel_cell(&hr[0].session_type, hr[0].fuel_start, hr[0].fuel_end), "77%→14%");
        assert_eq!(format_ve_cell(&hr[0].session_type, hr[0].ve_start, hr[0].ve_end), "100%→4%");

        let gt3_qualy_xml = r#"<rFactorXML><RaceResults>
            <TrackCourse>Autodromo Nazionale Monza</TrackCourse>
            <Qualify>
              <Driver>
                <Name>Luis Clement</Name>
                <CarType>McLaren 720S LMGT3 Evo</CarType>
                <CarClass>LMGT3</CarClass>
                <isPlayer>1</isPlayer>
                <Lap num="1" fuel="0.150" fuelUsed="0.020" ve="0.880" veUsed="0.040" s1="38.0" s2="39.0" s3="38.5">115.500</Lap>
              </Driver>
            </Qualify>
        </RaceResults></rFactorXML>"#;

        let gq = parse_xml_str(gt3_qualy_xml, "2026_12_26_11_15_00-01Q1.xml", "luis clement");
        assert_eq!(gq.len(), 1);
        assert_eq!(format_ve_cell(&gq[0].session_type, gq[0].ve_start, gq[0].ve_end), "92%");

        let lmp2_xml = r#"<rFactorXML><RaceResults>
            <TrackCourse>Autodromo Nazionale Monza</TrackCourse>
            <Race>
              <Driver>
                <Name>Luis Clement</Name>
                <CarType>Oreca 07 Gibson</CarType>
                <CarClass>LMP2</CarClass>
                <isPlayer>1</isPlayer>
                <Position>3</Position>
                <Lap num="1" fuel="0.600" fuelUsed="0.040" ve="0.000" veUsed="0.000" s1="35.0" s2="36.0" s3="35.0">106.000</Lap>
              </Driver>
            </Race>
        </RaceResults></rFactorXML>"#;

        let lp = parse_xml_str(lmp2_xml, "2026_12_26_11_30_00-01R1.xml", "luis clement");
        assert_eq!(lp.len(), 1);
        assert_eq!(lp[0].ve_start, None);
        assert_eq!(format_ve_cell(&lp[0].session_type, lp[0].ve_start, lp[0].ve_end), "-");
    }

    #[test]
    fn test_ideal_fuel_ratio_and_rest_snapshot() {
        // Algarve GT3 example: Fuel 78% -> 67% (11% used), VE 100% -> 88% (12% used)
        // Measured ratio = 11 / 12 = 0.9167, +2% safety = 0.935 -> "0.94"
        let info = compute_fuel_ratio("GT3", Some(0.78), Some(0.67), Some(1.00), Some(0.88), 8);
        assert_eq!(format_fuel_ratio_cell(info.as_ref()), "0.94");

        // Non-VE GTE example: Fuel 71% -> 63% over 4 laps = 2.0%/L
        let gte_info = compute_fuel_ratio("GTE", Some(0.71), Some(0.63), None, None, 4);
        assert_eq!(format_fuel_ratio_cell(gte_info.as_ref()), "2.0%/L");

        // REST API JSON parsing test
        let sess_json = r#"{"trackName":"Autodromo Nazionale Monza","session":"RACE","inRealtime":true}"#;
        let stand_json = r#"[{"driverName":"Other Driver","player":false,"carClass":"GT3","fuelFraction":0.50,"veFraction":0.50},{"driverName":"Luis Clement","player":true,"carClass":"GT3","fuelFraction":0.64,"veFraction":0.82}]"#;
        let sample = parse_lmu_rest_snapshot(sess_json, stand_json, "Luis Clement").unwrap();
        assert_eq!(sample.track, "Autodromo Nazionale Monza");
        assert_eq!(sample.session_type, "Race");
        assert_eq!(sample.driver_name, "Luis Clement");
        assert!((sample.fuel.unwrap() - 0.64).abs() < 1e-6);
        assert!((sample.ve.unwrap() - 0.82).abs() < 1e-6);
    }
}
