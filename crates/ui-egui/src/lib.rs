//! Thin egui shell: panels read engine state and call engine commands; no business logic here.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::Path;

mod brand;
pub mod icons;
use std::sync::{Arc, Mutex};

use egui::{Align2, Color32, FontId, Stroke};
use serde_json::json;
use stkcraft_engine::{Engine, engine_tai};
use stkcraft_render::{
    AccessOverlay, BodyCatalog, Camera, CentralBody, DisplayFrame, SceneImage, SceneOptions, ViewPreset, build_map_with_options,
    build_milky_way_view, build_scene_with_options, map_object_position, object_screen_position_in_frame, render_png,
};
use stkcraft_scenario::{Boresight, LengthUnit, ObjectKind, ObjectRef, Propagator, Scenario, SensorFov, TimeFormat};
use stkcraft_time::{format_julian_date, format_mjd, format_utc, format_utcg};

mod fonts;
mod theme;

pub use fonts::install as install_fonts;
pub use theme::{ThemePref, Tokens};

/// Install the product font stack and visual tokens on a fresh egui context.
pub fn install_appearance(ctx: &egui::Context) {
    theme::install(ctx);
    let _ = fonts::install(ctx);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Globe,
    Map,
    Galaxy,
}

/// Time span of a scenario in minutes after the epoch (0 .. duration).
pub fn time_range(scenario: &Scenario) -> (f64, f64) {
    let span = (scenario.stop.0 - scenario.start.0) / 60.0;
    if span.is_finite() && span > 0.0 { (0.0, span) } else { (0.0, 1.0) }
}

/// Advance the clock by a wall-clock delta, speed multiplier and playback range.
pub fn advance_minutes(minutes: f64, dt_seconds: f64, speed: f64, range: (f64, f64)) -> f64 {
    if !minutes.is_finite() || !dt_seconds.is_finite() || !speed.is_finite() || !range.1.is_finite() {
        return range.0;
    }
    let span = (range.1 - range.0).max(1.0);
    let next = minutes + dt_seconds * speed / 60.0;
    range.0 + (next - range.0).rem_euclid(span)
}

/// One row of the grouped object tree; sensors are depth 1 under their parent.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRow {
    pub name: String,
    pub kind: ObjectKind,
    pub depth: usize,
    /// Satellite propagator shown next to the object name.
    pub propagator: Option<Propagator>,
}

/// Flatten the scenario into grouped rows: satellites (with child sensors), facilities
/// (with child sensors), targets, then any orphan sensors.
pub fn object_tree(scenario: &Scenario) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    for satellite in &scenario.satellites {
        rows.push(TreeRow { name: satellite.name.clone(), kind: ObjectKind::Satellite, depth: 0, propagator: Some(satellite.propagator) });
        for sensor in scenario.sensors.iter().filter(|sensor| sensor.parent == satellite.name) {
            rows.push(TreeRow { name: sensor.name.clone(), kind: ObjectKind::Sensor, depth: 1, propagator: None });
        }
    }
    for facility in &scenario.facilities {
        rows.push(TreeRow { name: facility.name.clone(), kind: ObjectKind::Facility, depth: 0, propagator: None });
        for sensor in scenario.sensors.iter().filter(|sensor| sensor.parent == facility.name) {
            rows.push(TreeRow { name: sensor.name.clone(), kind: ObjectKind::Sensor, depth: 1, propagator: None });
        }
    }
    for target in &scenario.targets {
        rows.push(TreeRow { name: target.name.clone(), kind: ObjectKind::Target, depth: 0, propagator: None });
    }
    for sensor in &scenario.sensors {
        let known = scenario.satellites.iter().any(|satellite| satellite.name == sensor.parent)
            || scenario.facilities.iter().any(|facility| facility.name == sensor.parent);
        if !known {
            rows.push(TreeRow { name: sensor.name.clone(), kind: ObjectKind::Sensor, depth: 0, propagator: None });
        }
    }
    rows
}

/// Render a length in the scenario display unit.
pub fn format_length(scenario: &Scenario, km: f64) -> String {
    let unit = scenario.display.length_unit;
    format!("{:.3} {}", unit.from_km(km), unit.symbol())
}

/// Format the current engine time according to the scenario display format.
pub fn format_clock(scenario: &Scenario, tai: stkcraft_time::TaiSeconds) -> String {
    let formatted = match scenario.display.time_format {
        TimeFormat::Iso => format_utc(tai),
        TimeFormat::UtcG => format_utcg(tai),
        TimeFormat::Jd => format_julian_date(tai),
        TimeFormat::Mjd => format_mjd(tai),
    };
    formatted.unwrap_or_else(|_| "—".to_string())
}

fn kind_label(language: Language, kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Satellite => language.t("satellites"),
        ObjectKind::Facility => language.t("facilities"),
        ObjectKind::Target => language.t("targets"),
        ObjectKind::Sensor => language.t("sensors"),
    }
}

trait EngineBodyExt {
    fn supports_engine_body(self) -> bool;
}

impl EngineBodyExt for CentralBody {
    fn supports_engine_body(self) -> bool {
        matches!(self, CentralBody::Earth | CentralBody::Moon | CentralBody::Sun)
    }
}

fn requested_body_from_args() -> Option<CentralBody> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--body" {
            let value = args.next()?;
            return CentralBody::from_id(&value.to_ascii_lowercase());
        }
    }
    None
}

fn kind_text(language: Language, kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Satellite => language.t("satellite_s"),
        ObjectKind::Facility => language.t("facility_s"),
        ObjectKind::Target => language.t("target_s"),
        ObjectKind::Sensor => language.t("sensor_s"),
    }
}

fn scene_image_key(image: &SceneImage) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    image.image_width.hash(&mut hasher);
    image.image_height.hash(&mut hasher);
    image.background.hash(&mut hasher);
    image.rgba.hash(&mut hasher);
    hasher.finish()
}

fn scene_image_texture(image: &SceneImage) -> egui::ColorImage {
    const MAX_SIDE: u32 = 256;
    if image.image_width <= MAX_SIDE && image.image_height <= MAX_SIDE {
        return egui::ColorImage::from_rgba_unmultiplied([image.image_width as usize, image.image_height as usize], &image.rgba);
    }
    if let Some(source) = image::RgbaImage::from_raw(image.image_width, image.image_height, image.rgba.clone()) {
        let scale = MAX_SIDE as f32 / image.image_width.max(image.image_height) as f32;
        let width = ((image.image_width as f32 * scale).round() as u32).max(1);
        let height = ((image.image_height as f32 * scale).round() as u32).max(1);
        let resized = image::imageops::resize(&source, width, height, image::imageops::FilterType::Triangle);
        return egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], resized.as_raw());
    }
    egui::ColorImage::default()
}

fn body_spec_text(language: Language, spec: &stkcraft_render::BodySpec) -> String {
    if spec.orbit.is_some() || spec.id == "pluto" { format!("{} ({})", spec.name, language.t("approx")) } else { spec.name.to_string() }
}

fn body_option_text(language: Language, body: CentralBody) -> String {
    match BodyCatalog::get(body.body_id()) {
        Some(spec) => body_spec_text(language, spec),
        None => body.as_str().to_string(),
    }
}

fn parse_central_body(value: &str) -> Option<CentralBody> {
    match value.to_ascii_lowercase().as_str() {
        "earth" => Some(CentralBody::Earth),
        "sun" => Some(CentralBody::Sun),
        "moon" => Some(CentralBody::Moon),
        _ => None,
    }
}

fn parse_display_frame(value: &str) -> Option<DisplayFrame> {
    match value.to_ascii_lowercase().as_str() {
        "icrf" | "j2000" | "gcrf" | "tod" | "mod" => Some(match value.to_ascii_lowercase().as_str() {
            "j2000" => DisplayFrame::J2000,
            "gcrf" => DisplayFrame::Gcrf,
            "tod" => DisplayFrame::Tod,
            "mod" => DisplayFrame::Mod,
            _ => DisplayFrame::Icrf,
        }),
        "itrf" | "ecef" | "fixed" => Some(DisplayFrame::Itrf),
        "teme" => Some(DisplayFrame::Teme),
        _ => None,
    }
}

fn kind_color(kind: ObjectKind) -> [u8; 3] {
    match kind {
        ObjectKind::Satellite => [80, 200, 255],
        ObjectKind::Facility => [110, 220, 150],
        ObjectKind::Target => [235, 170, 90],
        ObjectKind::Sensor => [210, 140, 235],
    }
}

#[derive(Clone, Debug)]
pub enum PendingEdit {
    Facility { name: String, lat: f64, lon: f64, height: f64, mask: f64 },
    Target { name: String, lat: f64, lon: f64, height: f64, mask: f64 },
    Sensor { name: String, rect: bool, half: f64, half_w: f64, half_h: f64, tracking: bool, target: String, az: f64, el: f64 },
}

#[derive(Clone, Debug)]
pub struct EditBuffers {
    lat: f64,
    lon: f64,
    height: f64,
    mask: f64,
    rect: bool,
    half: f64,
    half_w: f64,
    half_h: f64,
    tracking: bool,
    target: String,
    az: f64,
    el: f64,
}

impl Default for EditBuffers {
    fn default() -> Self {
        Self {
            lat: 0.0,
            lon: 0.0,
            height: 0.0,
            mask: 0.0,
            rect: false,
            half: 30.0,
            half_w: 20.0,
            half_h: 10.0,
            tracking: false,
            target: String::new(),
            az: 0.0,
            el: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    En,
    ZhHans,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::En, Self::ZhHans];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::ZhHans => "简体中文",
        }
    }

    /// Central string table. The English entry is the fallback for unknown keys.
    pub fn t(self, key: &'static str) -> &'static str {
        let (english, chinese) = match key {
            "play" => ("Play", "播放"),
            "pause" => ("Pause", "暂停"),
            "reset_time" => ("Reset time", "重置时间"),
            "globe" => ("3D Globe", "3D 地球"),
            "map" => ("2D Map", "2D 地图"),
            "reset_camera" => ("Reset camera", "重置相机"),
            "frame_selected" => ("Frame selected", "聚焦选中"),
            "zoom_out" => ("Zoom -", "缩小"),
            "objects" => ("Objects", "对象"),
            "body_sun_system" => ("Sun · Solar System", "太阳 · 太阳系"),
            "zoom_in" => ("Zoom +", "放大"),
            "body" => ("Body", "中心天体"),
            "frame" => ("Frame", "显示帧"),
            "units" => ("Units", "单位"),
            "time" => ("Time", "时间"),
            "load" => ("Load", "加载"),
            "language" => ("Language", "语言"),
            "scenario_tree" => ("Scenario tree", "场景树"),
            "properties" => ("Properties", "属性"),
            "legend" => ("Legend", "图例"),
            "access" => ("Access", "可见性"),
            "report" => ("Report", "报告"),
            "import_sc" => ("Import STK .sc", "导入 STK .sc"),
            "kernels" => ("SPICE Kernels", "SPICE 内核"),
            "ai" => ("AI Assistant", "AI 助手"),
            "standards" => ("Standards Library", "资料库"),
            "knowledge" => ("Knowledge", "知识库"),
            "skill_details" => ("Skill details", "技能详情"),
            "ai_status" => ("AI status", "AI 状态"),
            "consent" => ("Consent to send the question", "同意发送问题"),
            "ask" => ("Ask", "提问"),
            "answer" => ("Answer", "回答"),
            "citations" => ("Citations", "引用"),
            "mount" => ("Mount", "挂载"),
            "search" => ("Search", "搜索"),
            "get" => ("Get document", "获取文档"),
            "search_commands" => ("Search commands", "搜索命令"),
            "no_commands" => ("No matching commands", "没有匹配的命令"),
            "close" => ("Close", "关闭"),
            "status" => ("Status", "状态"),
            "version" => ("Version", "版本"),
            "commit" => ("Commit", "提交"),
            "build" => ("Build date", "构建日期"),
            "profile" => ("Profile", "构建配置"),
            "target" => ("Target", "目标平台"),
            "commands" => ("Commands", "命令数"),
            "command_hint" => ("Ctrl+K command palette", "Ctrl+K 命令面板"),
            "file" => ("File", "文件"),
            "edit" => ("Edit", "编辑"),
            "view" => ("View", "视图"),
            "scenario" => ("Scenario", "场景"),
            "tools" => ("Tools", "工具"),
            "help" => ("Help", "帮助"),
            "new" => ("New", "新建"),
            "open" => ("Open…", "打开…"),
            "save_as" => ("Save As…", "另存为…"),
            "create" => ("Create", "创建"),
            "cancel" => ("Cancel", "取消"),
            "discard" => ("Discard", "放弃"),
            "save" => ("Save", "保存"),
            "import" => ("Import", "导入"),
            "rename" => ("Rename", "重命名"),
            "undo" => ("Undo", "撤销"),
            "satellites" => ("Satellites", "卫星"),
            "satellite_s" => ("Satellite", "卫星"),
            "facility_s" => ("Facility", "设施"),
            "target_s" => ("Target", "目标"),
            "sensor_s" => ("Sensor", "传感器"),
            "inclination" => ("Inclination", "倾角"),
            "raan" => ("RAAN", "升交点赤经"),
            "eccentricity" => ("Eccentricity", "偏心率"),
            "period" => ("Period", "周期"),
            "semi_major" => ("Semi-major axis", "半长轴"),
            "radius" => ("Radius", "半径"),
            "propagator" => ("Propagator", "传播器"),
            "hpop_none" => ("HPOP: not configured", "HPOP：未配置"),
            "selected_label" => ("Selected", "已选"),
            "visible" => ("Visible", "可见"),
            "hidden" => ("Hidden", "已隐藏"),
            "facilities" => ("Facilities", "设施"),
            "targets" => ("Targets", "目标"),
            "sensors" => ("Sensors", "传感器"),
            "select_object" => ("Select an object in the tree or legend", "在场景树或图例中选择对象"),
            "clock" => ("Clock", "时钟"),
            "start" => ("Start", "开始"),
            "duration" => ("Duration", "时长"),
            "central_body" => ("Central body", "中心天体"),
            "display_frame" => ("Display frame", "显示帧"),
            "units_label" => ("Units", "单位"),
            "time_label" => ("Time format", "时间格式"),
            "policy" => ("Policy", "策略"),
            "canvas_hint" => ("Drag to orbit · right-drag to pan · scroll to zoom", "拖拽旋转 · 右键平移 · 滚轮缩放"),
            "galaxy" => ("Galaxy", "银河"),
            "solar_system" => ("Solar System", "太阳系"),
            "star" => ("Star", "恒星"),
            "planets" => ("Planets", "行星"),
            "dwarf_planets" => ("Dwarf planets", "矮行星"),
            "moons" => ("Moons", "卫星"),
            "approx" => ("approx", "近似"),
            "brand_tagline" => ("Space mission analysis, open and native", "开放、原生的空间任务分析"),
            "recent" => ("Recent projects", "最近项目"),
            "capabilities" => ("Capabilities", "能力"),
            "none" => ("(none)", "（无）"),
            "cap_ccsds" => ("CCSDS-first navigation data", "CCSDS 优先的导航数据"),
            "cap_spice" => ("SPICE kernels and ephemerides", "SPICE 内核与星历"),
            "cap_access" => ("Access and coverage analysis", "可见性与覆盖分析"),
            "cap_ai" => ("Local, private AI assistance", "本地私有 AI 助手"),
            "add" => ("Add", "添加"),
            "new_tagline" => ("Start a blank mission scenario", "创建空白任务场景"),
            "open_tagline" => ("Open an existing .stkcraft project", "打开已有 .stkcraft 工程"),
            "sample_tagline" => ("Explore a ready-made demo scenario", "载入预置演示场景"),
            "empty_hint" => ("Nothing selected", "未选择对象"),
            "redo" => ("Redo", "重做"),
            "delete" => ("Delete", "删除"),
            "show" => ("Show", "显示"),
            "hide" => ("Hide", "隐藏"),
            "welcome_title" => ("Welcome to STKCraft", "欢迎使用 STKCraft"),
            "welcome_hint" => ("Create a new scenario, open a project, or load the sample.", "新建场景、打开工程，或载入示例。"),
            "sample" => ("Load sample", "载入示例"),
            "unsaved" => ("Unsaved changes", "未保存的更改"),
            "unsaved_hint" => ("Save before continuing?", "继续前是否保存？"),
            "dirty" => ("Unsaved", "未保存"),
            "saved" => ("Saved", "已保存"),
            "shortcuts" => ("Keyboard shortcuts", "快捷键"),
            "scenario_props" => ("Scenario properties", "场景属性"),
            "create_satellite" => ("New satellite", "新建卫星"),
            "create_facility" => ("New facility", "新建设施"),
            "create_target" => ("New target", "新建目标"),
            "create_sensor" => ("New sensor", "新建传感器"),
            "name" => ("Name", "名称"),
            "latitude" => ("Latitude", "纬度"),
            "longitude" => ("Longitude", "经度"),
            "height" => ("Height", "高度"),
            "tle1" => ("TLE line 1", "TLE 第 1 行"),
            "tle2" => ("TLE line 2", "TLE 第 2 行"),
            "parent" => ("Parent", "父对象"),
            "half_angle" => ("Half angle", "半角"),
            "azimuth" => ("Azimuth", "方位角"),
            "elevation" => ("Elevation", "俯仰角"),
            "create_object" => ("Create object", "创建对象"),
            "rename_object" => ("Rename object", "重命名对象"),
            "properties_tab" => ("Properties", "属性"),
            "access_tab" => ("Access", "可见性"),
            "report_tab" => ("Report", "报告"),
            "tools_tab" => ("Tools", "工具"),
            "file_new" => ("New Scenario", "新建场景"),
            "file_open" => ("Open Scenario…", "打开场景…"),
            "file_save" => ("Save Scenario", "保存场景"),
            "file_save_as" => ("Save Scenario As…", "场景另存为…"),
            "export_png" => ("Export PNG", "导出 PNG"),
            "command_palette" => ("Command palette", "命令面板"),
            "no_scenario" => ("No scenario", "无场景"),
            "about" => ("About", "关于"),
            "palette_hint" => ("Enter a command id or label", "输入命令 id 或名称"),
            _ => return key,
        };
        if matches!(self, Self::ZhHans) { chinese } else { english }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightTab {
    Properties,
    Access,
    Report,
    Tools,
}

impl RightTab {
    pub const ALL: [Self; 4] = [Self::Properties, Self::Access, Self::Report, Self::Tools];

    pub fn as_key(self) -> &'static str {
        match self {
            Self::Properties => "properties_tab",
            Self::Access => "access_tab",
            Self::Report => "report_tab",
            Self::Tools => "tools_tab",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateKind {
    Satellite,
    Facility,
    Target,
    Sensor,
}

#[derive(Clone, Debug)]
pub struct CreateDialog {
    pub kind: CreateKind,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub height: f64,
    pub tle1: String,
    pub tle2: String,
    pub parent: String,
    pub half: f64,
    pub az: f64,
    pub el: f64,
}

impl CreateDialog {
    fn new(kind: CreateKind) -> Self {
        Self {
            kind,
            name: String::new(),
            lat: 0.0,
            lon: 0.0,
            height: 0.0,
            tle1: "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999".to_string(),
            tle2: "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345".to_string(),
            parent: String::new(),
            half: 30.0,
            az: 0.0,
            el: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub enum PendingFile {
    New,
    Sample,
    OpenDialog,
    Open(std::path::PathBuf),
    Save,
    SaveAsDialog,
    SaveAs(std::path::PathBuf),
}

#[derive(Clone, Debug)]
pub enum ObjectAction {
    Create(CreateKind),
    Rename(String),
    Delete(String),
    ToggleHidden(String),
}

pub struct StkApp {
    engine: Arc<Mutex<Engine>>,
    playing: bool,
    speed: f64,
    view: View,
    camera: Camera,
    selected: Option<String>,
    frame_selected: bool,
    save_path: String,
    status: String,
    central_body: CentralBody,
    central_body_override: bool,
    display_frame: DisplayFrame,
    engine_central_body: Option<String>,
    engine_display_frame: Option<String>,
    eop_summary: String,
    notes: Vec<String>,
    pending_propagator: Option<(String, Propagator)>,
    edit: EditBuffers,
    edit_for: Option<String>,
    pending_edit: Option<PendingEdit>,
    access_from: Option<String>,
    access_to: Option<String>,
    access_min_elevation: f64,
    access_min_elevation_on: bool,
    access_range_min: f64,
    access_range_max: f64,
    access_range_on: bool,
    access_los: bool,
    access_cone_on: bool,
    access_cone_half: f64,
    access_rect_on: bool,
    access_rect_width: f64,
    access_rect_height: f64,
    access_tracking: bool,
    access_windows: Vec<(f64, f64)>,
    access_status: String,
    pending_access_compute: bool,
    pending_export_png: bool,
    report_kind: String,
    report_target: String,
    report_access_to: String,
    report_format: String,
    report_content: String,
    report_status: String,
    report_save_path: String,
    report_chart_format: String,
    report_width: u32,
    report_height: u32,
    stk_import_path: String,
    stk_import_report: String,
    stk_import_status: String,
    kernel_path: String,
    kernel_list_text: String,
    kernel_state_text: String,
    kernel_status: String,
    kernel_target: i32,
    kernel_center: i32,
    kernel_et: f64,
    language: Language,
    palette_open: bool,
    palette_query: String,
    about_open: bool,
    ai_consent: bool,
    ai_question: String,
    ai_answer: String,
    ai_citations: String,
    ai_status: String,
    standards_path: String,
    standards_status: String,
    standards_query: String,
    standards_hits: Vec<(String, String, String)>,
    standards_selected: Option<String>,
    standards_result: String,
    knowledge_status: String,
    knowledge_query: String,
    knowledge_hits: Vec<(String, String, String)>,
    knowledge_selected: Option<String>,
    knowledge_detail: String,
    ui_screenshot: Option<std::path::PathBuf>,
    ui_screenshot_size: Option<(u32, u32)>,
    ui_screenshot_requested: bool,
    ui_screenshot_frames: u32,
    active_tab: RightTab,
    create_dialog: Option<CreateDialog>,
    rename_target: Option<String>,
    rename_new_name: String,
    pending_object: Option<ObjectAction>,
    pending_file: Option<PendingFile>,
    confirm_discard: Option<PendingFile>,
    hidden: std::collections::HashSet<String>,
    dirty: bool,
    shortcuts_open: bool,
    recent_projects: Vec<String>,
    force_file_menu: bool,
    theme_pref: ThemePref,
    brand_image: Option<image::RgbaImage>,
    brand_texture: Option<egui::TextureHandle>,
    brand_icon_sent: bool,
    image_textures: std::collections::HashMap<u64, egui::TextureHandle>,
    pending_body: Option<CentralBody>,
}

impl StkApp {
    pub fn new(engine: Arc<Mutex<Engine>>) -> Self {
        let mut app = Self {
            engine,
            playing: false,
            speed: 60.0,
            view: View::Globe,
            camera: Camera::default(),
            selected: None,
            frame_selected: false,
            save_path: "stkcraft-save.stkcraft".to_string(),
            status: String::new(),
            central_body: CentralBody::Earth,
            central_body_override: false,
            display_frame: DisplayFrame::Icrf,
            engine_central_body: None,
            engine_display_frame: None,
            eop_summary: "EOP: not available (M2 engine pending)".to_string(),
            notes: Vec::new(),
            pending_propagator: None,
            edit: EditBuffers::default(),
            edit_for: None,
            pending_edit: None,
            access_from: None,
            access_to: None,
            access_min_elevation: 10.0,
            access_min_elevation_on: true,
            access_range_min: 0.0,
            access_range_max: 100_000.0,
            access_range_on: false,
            access_los: false,
            access_cone_on: false,
            access_cone_half: 30.0,
            access_rect_on: false,
            access_rect_width: 20.0,
            access_rect_height: 10.0,
            access_tracking: false,
            access_windows: Vec::new(),
            access_status: "Access: not computed".to_string(),
            pending_access_compute: false,
            pending_export_png: false,
            report_kind: "orbit".to_string(),
            report_target: String::new(),
            report_access_to: String::new(),
            report_format: "txt".to_string(),
            report_content: String::new(),
            report_status: "Report: idle".to_string(),
            report_save_path: "dist/report.txt".to_string(),
            report_chart_format: "svg".to_string(),
            report_width: 800,
            report_height: 500,
            stk_import_path: String::new(),
            stk_import_report: String::new(),
            stk_import_status: "STK import: idle".to_string(),
            kernel_path: String::new(),
            kernel_list_text: "No kernels loaded".to_string(),
            kernel_state_text: String::new(),
            kernel_status: "Kernels: idle".to_string(),
            kernel_target: 0,
            kernel_center: 0,
            kernel_et: 0.0,
            language: if std::env::var("STKCRAFT_LANG").map(|value| value.to_ascii_lowercase().starts_with("zh")).unwrap_or(false) {
                Language::ZhHans
            } else {
                Language::En
            },
            palette_open: false,
            palette_query: String::new(),
            about_open: false,
            ai_consent: false,
            ai_question: String::new(),
            ai_answer: String::new(),
            ai_citations: String::new(),
            ai_status: "AI: idle".to_string(),
            standards_path: String::new(),
            standards_status: "Standards: not mounted".to_string(),
            standards_query: String::new(),
            standards_hits: Vec::new(),
            standards_selected: None,
            standards_result: String::new(),
            knowledge_status: "Knowledge: idle".to_string(),
            knowledge_query: String::new(),
            knowledge_hits: Vec::new(),
            knowledge_selected: None,
            knowledge_detail: String::new(),
            ui_screenshot: None,
            ui_screenshot_size: {
                let mut args = std::env::args().skip(1);
                let mut width = None;
                let mut height = None;
                while let Some(arg) = args.next() {
                    if arg == "--width" {
                        width = args.next().and_then(|value| value.parse::<u32>().ok());
                    } else if arg == "--height" {
                        height = args.next().and_then(|value| value.parse::<u32>().ok());
                    }
                }
                width.zip(height)
            },
            ui_screenshot_requested: false,
            ui_screenshot_frames: 0,
            active_tab: RightTab::Properties,
            create_dialog: None,
            rename_target: None,
            rename_new_name: String::new(),
            pending_object: None,
            pending_file: None,
            confirm_discard: None,
            hidden: std::collections::HashSet::new(),
            dirty: false,
            shortcuts_open: false,
            recent_projects: Vec::new(),
            force_file_menu: false,
            theme_pref: theme::theme_pref(),
            brand_image: brand::load(),
            brand_texture: None,
            brand_icon_sent: false,
            image_textures: std::collections::HashMap::new(),
            pending_body: None,
        };
        {
            let Ok(engine) = app.engine.lock() else {
                return app;
            };
            app.selected = engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone()));
        }
        if let Ok(state) = std::env::var("STKCRAFT_UI_STATE") {
            match state.as_str() {
                "create-satellite" => {
                    let mut dialog = CreateDialog::new(CreateKind::Satellite);
                    dialog.name = "SAT-NEW".to_string();
                    app.create_dialog = Some(dialog);
                }
                "file-menu" => app.force_file_menu = true,
                "about" => app.about_open = true,
                "galaxy" => app.view = View::Galaxy,
                _ => {}
            }
        }
        app
    }

    /// Select the central body for the 3D scene. The app's --body argument is read here because
    /// the app (outside this crate) maps only Earth/Moon/Sun; the catalog knows all 32 bodies.
    pub fn set_central_body(&mut self, body: CentralBody) {
        let requested = requested_body_from_args().unwrap_or(body);
        self.select_body(requested);
    }

    fn select_body(&mut self, body: CentralBody) {
        self.central_body = body;
        self.central_body_override = true;
        self.camera.reset();
        if body.supports_engine_body() {
            self.apply_engine_display();
        } else {
            self.status = format!("Display-only body: {} (approx)", body.as_str());
        }
    }

    /// Request a full-window UI screenshot after the next frame, then close the app.
    pub fn set_ui_screenshot(&mut self, path: std::path::PathBuf) {
        self.ui_screenshot = Some(path);
    }

    fn advance(&mut self, dt_seconds: f64) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let range = engine.scenario.as_ref().map(time_range).unwrap_or((0.0, 1.0));
        engine.minutes = advance_minutes(engine.minutes, dt_seconds, self.speed, range);
    }

    fn undo(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("edit.undo", &Default::default()) {
            Ok(_) => {
                self.dirty = true;
                self.status = "Undo".to_string();
            }
            Err(err) => self.status = format!("Undo: {err}"),
        }
        drop(engine);
        self.forget_missing_selection();
    }

    fn redo(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("edit.redo", &Default::default()) {
            Ok(_) => {
                self.dirty = true;
                self.status = "Redo".to_string();
            }
            Err(err) => self.status = format!("Redo: {err}"),
        }
        drop(engine);
        self.forget_missing_selection();
    }

    fn forget_missing_selection(&mut self) {
        let Some(name) = self.selected.clone() else {
            return;
        };
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let exists = engine.scenario.as_ref().is_some_and(|scenario| scenario.object(&name).is_some());
        if !exists {
            self.selected = None;
        }
    }

    fn set_unit(&mut self, unit: LengthUnit) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        self.status = match engine.execute("units.set", &json!({ "lengthUnit": unit.symbol() })) {
            Ok(_) => format!("Unit: {}", unit.symbol()),
            Err(err) => format!("Unit: {err}"),
        };
    }

    fn set_time_format(&mut self, format: TimeFormat) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        self.status = match engine.execute("time.format", &json!({ "format": format.as_str() })) {
            Ok(_) => format!("Time format: {}", format.as_str()),
            Err(err) => format!("Time format: {err}"),
        };
    }

    /// Ask the engine for central body / display frame / EOP state when it exposes it.
    fn sync_engine_display(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let Ok(info) = engine.execute("scenario.info", &Default::default()) else {
            return;
        };
        if let Some(value) = info.get("centralBody").and_then(serde_json::Value::as_str) {
            self.engine_central_body = Some(value.to_string());
            if !self.central_body_override {
                self.central_body = parse_central_body(value).unwrap_or(self.central_body);
            }
        }
        if let Some(value) = info.get("displayFrame").and_then(serde_json::Value::as_str) {
            self.engine_display_frame = Some(value.to_string());
            self.display_frame = parse_display_frame(value).unwrap_or(self.display_frame);
        }
        self.eop_summary = match info.get("eop") {
            Some(serde_json::Value::Object(values)) => {
                let ut1 = values.get("ut1MinusUtcS").and_then(serde_json::Value::as_f64);
                let xp = values.get("xpArcsec").and_then(serde_json::Value::as_f64);
                let yp = values.get("ypArcsec").and_then(serde_json::Value::as_f64);
                match (ut1, xp, yp) {
                    (Some(ut1), Some(xp), Some(yp)) => format!("EOP: UT1-UTC {ut1:.3} s, xp {xp:.3} as, yp {yp:.3} as"),
                    _ => "EOP: incomplete values".to_string(),
                }
            }
            Some(serde_json::Value::String(text)) => format!("EOP: {text}"),
            _ => "EOP: default (zero) — configure with eop.set".to_string(),
        };
    }

    /// Send body.set / frame.set to the engine; keep the local display state either way so the
    /// view stays usable while the M2 engine commands are still landing.
    fn apply_engine_display(&mut self) {
        let engine_body = if self.central_body.supports_engine_body() { Some(self.central_body.engine_code()) } else { None };
        let frame = self.display_frame.engine_code();
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let body_result = match engine_body {
            Some(body) => engine
                .execute("body.set", &serde_json::json!({"body": body}))
                .or_else(|_| engine.execute("body.set", &serde_json::json!({"name": body}))),
            None => Ok(serde_json::Value::Null),
        };
        let frame_result = engine
            .execute("frame.set", &serde_json::json!({"frame": frame}))
            .or_else(|_| engine.execute("frame.set", &serde_json::json!({"name": frame})));
        self.status = match (engine_body.is_some(), body_result, frame_result) {
            (true, Ok(_), Ok(_)) => format!("Body {} · frame {}", self.central_body.as_str(), self.display_frame.as_str()),
            (false, _, Ok(_)) => format!("Display-only body: {} (approx) · frame {}", self.central_body.as_str(), self.display_frame.as_str()),
            (_, body, frame) => format!(
                "Display-only: body.set {}{} · frame.set {}{}",
                if body.is_ok() { "ok" } else { "unavailable" },
                if body.is_ok() { "" } else { " (M2 engine pending)" },
                if frame.is_ok() { "ok" } else { "unavailable" },
                if frame.is_ok() { "" } else { " (M2 engine pending)" }
            ),
        };
    }

    fn apply_edit(&mut self, edit: PendingEdit) {
        let (id, params) = match edit {
            PendingEdit::Facility { name, lat, lon, height, mask } => {
                ("facility.set", serde_json::json!({"name": name, "latDeg": lat, "lonDeg": lon, "heightKm": height, "elevationMaskDeg": mask}))
            }
            PendingEdit::Target { name, lat, lon, height, mask } => {
                ("target.set", serde_json::json!({"name": name, "latDeg": lat, "lonDeg": lon, "heightKm": height, "elevationMaskDeg": mask}))
            }
            PendingEdit::Sensor { name, rect, half, half_w, half_h, tracking, target, az, el } => {
                let mut params = serde_json::json!({"name": name});
                if rect {
                    params["fovType"] = serde_json::json!("rect");
                    params["halfWidthDeg"] = serde_json::json!(half_w);
                    params["halfHeightDeg"] = serde_json::json!(half_h);
                } else {
                    params["fovType"] = serde_json::json!("cone");
                    params["halfAngleDeg"] = serde_json::json!(half);
                }
                if tracking {
                    params["boresight"] = serde_json::json!("tracking");
                    params["target"] = serde_json::json!(target);
                } else {
                    params["boresight"] = serde_json::json!("fixed");
                    params["azDeg"] = serde_json::json!(az);
                    params["elDeg"] = serde_json::json!(el);
                }
                ("sensor.set", params)
            }
        };
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        self.status = match engine.execute(id, &params) {
            Ok(_) => {
                self.dirty = true;
                format!("Applied {id}")
            }
            Err(err) => format!("{id} failed: {err}"),
        };
    }

    fn set_propagator(&mut self, name: &str, propagator: Propagator) {
        let mut params = serde_json::json!({"name": name, "propagator": propagator.as_str()});
        if propagator == Propagator::Hpop {
            params["gravityDegree"] = serde_json::json!(8);
            params["drag"] = serde_json::json!(false);
            params["srp"] = serde_json::json!(false);
            params["thirdBody"] = serde_json::json!(false);
            params["stepSeconds"] = serde_json::json!(60.0);
        }
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        self.status = match engine.execute("propagator.set", &params) {
            Ok(_) => {
                self.dirty = true;
                format!("Propagator: {} ({})", name, propagator.as_str())
            }
            Err(err) => format!("propagator.set failed: {err}"),
        };
    }

    fn access_overlay(&self) -> Option<AccessOverlay> {
        let (Some(from), Some(to)) = (self.access_from.clone(), self.access_to.clone()) else {
            return None;
        };
        if self.access_windows.is_empty() {
            return None;
        }
        Some(AccessOverlay { from, to, windows: self.access_windows.clone(), color: [110, 220, 255] })
    }

    fn compute_access(&mut self, from: &str, to: &str, start_minutes: f64, stop_minutes: f64) {
        let mut constraints = Vec::new();
        if self.access_min_elevation_on {
            constraints.push(serde_json::json!({"type": "minElevation", "minElevationDeg": self.access_min_elevation}));
        }
        if self.access_range_on {
            constraints.push(serde_json::json!({"type": "range", "minKm": self.access_range_min, "maxKm": self.access_range_max}));
        }
        if self.access_los {
            constraints.push(serde_json::json!("los"));
        }
        if self.access_cone_on {
            constraints.push(serde_json::json!({"type": "cone", "halfAngleDeg": self.access_cone_half}));
        }
        if self.access_rect_on {
            constraints.push(serde_json::json!({"type": "rect", "halfWidthDeg": self.access_rect_width, "halfHeightDeg": self.access_rect_height}));
        }
        if self.access_tracking {
            constraints.push(serde_json::json!("tracking"));
        }
        let params = serde_json::json!({
            "from": from,
            "to": to,
            "startMinutes": start_minutes,
            "stopMinutes": stop_minutes,
            "stepSeconds": 60.0,
            "toleranceSeconds": 1.0,
            "constraints": constraints,
        });
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("access.compute", &params) {
            Ok(result) => {
                let windows = result
                    .get("windows")
                    .and_then(serde_json::Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(|window| {
                                let start = window.get("startMinutes").and_then(serde_json::Value::as_f64)?;
                                let end = window.get("endMinutes").and_then(serde_json::Value::as_f64)?;
                                Some((start, end))
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                self.access_status = format!("Access: {} window(s)", windows.len());
                self.access_windows = windows;
            }
            Err(err) => {
                self.access_windows.clear();
                self.access_status = format!("Access failed: {err}");
            }
        }
    }

    fn apply_preset(&mut self, preset: ViewPreset) {
        match preset {
            ViewPreset::Inertial => self.display_frame = DisplayFrame::Icrf,
            ViewPreset::EarthFixed => self.display_frame = DisplayFrame::Itrf,
            ViewPreset::TopDown => {}
        }
        self.camera.preset(preset);
        self.apply_engine_display();
        self.status = format!("View preset: {} (zoom {:.2})", preset.as_str(), self.camera.zoom);
    }

    fn export_png_to(&mut self, path: &str, width: u32, height: u32) {
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            self.status = "Export PNG: no scenario".to_string();
            return;
        };
        let options =
            SceneOptions { selected: self.selected.clone(), label_avoidance: true, scale_and_axes: true, frame_selected: self.frame_selected };
        self.frame_selected = false;
        let scene = match self.view {
            View::Globe => {
                build_scene_with_options(scenario, engine.minutes, self.camera, self.display_frame, self.central_body, &options, width, height)
            }
            View::Map => build_map_with_options(scenario, engine.minutes, width, height, &options),
            View::Galaxy => build_milky_way_view(scenario, engine.minutes, width, height),
        };
        self.status = match render_png(&scene, width, height, Path::new(path)) {
            Ok(()) => format!("Exported {path} ({width}x{height})"),
            Err(err) => format!("Export PNG failed: {err}"),
        };
    }

    fn report_params(&self) -> serde_json::Value {
        let mut params = serde_json::json!({
            "kind": self.report_kind,
            "target": self.report_target,
            "format": self.report_format,
        });
        if self.report_kind == "access" {
            params["from"] = serde_json::json!(self.report_target);
            params["to"] = serde_json::json!(self.report_access_to);
        }
        params
    }

    fn generate_report(&mut self) {
        let params = self.report_params();
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("report.generate", &params) {
            Ok(result) => {
                self.report_content = result.get("content").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                let rows = result.get("count").and_then(serde_json::Value::as_u64).unwrap_or(0);
                self.report_status = format!("Report: {} row(s), {} format", rows, self.report_format);
            }
            Err(err) => {
                self.report_content.clear();
                self.report_status = format!("Report failed: {err}");
            }
        }
    }

    fn save_report(&mut self) {
        let mut params = self.report_params();
        params["path"] = serde_json::json!(self.report_save_path);
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("report.generate", &params) {
            Ok(result) => {
                let bytes = result.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                self.report_status = format!("Report saved: {} ({bytes} bytes)", self.report_save_path);
            }
            Err(err) => self.report_status = format!("Report save failed: {err}"),
        }
    }

    fn export_chart_to(&mut self, path: &str, width: u32, height: u32) {
        let mut params = self.report_params();
        params["format"] = serde_json::json!(self.report_chart_format);
        params["path"] = serde_json::json!(path);
        params["width"] = serde_json::json!(width);
        params["height"] = serde_json::json!(height);
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("report.chart", &params) {
            Ok(result) => {
                let bytes = result.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                self.report_status = format!("Chart exported: {path} ({bytes} bytes, {width}x{height})");
            }
            Err(err) => self.report_status = format!("Chart export failed: {err}"),
        }
    }

    fn export_chart(&mut self) {
        let path = format!("dist/report-chart.{}", self.report_chart_format);
        self.export_chart_to(&path, self.report_width, self.report_height);
    }

    fn draw_report(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("report"));
        ui.horizontal(|ui| {
            ui.label("Kind");
            egui::ComboBox::from_id_salt("report-kind").selected_text(&self.report_kind).show_ui(ui, |ui| {
                for kind in ["orbit", "access", "object"] {
                    ui.selectable_value(&mut self.report_kind, kind.to_string(), kind);
                }
            });
            egui::ComboBox::from_id_salt("report-format").selected_text(&self.report_format).show_ui(ui, |ui| {
                for format in ["txt", "csv"] {
                    ui.selectable_value(&mut self.report_format, format.to_string(), format);
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(if self.report_kind == "access" { "From" } else { "Target" });
            ui.add(egui::TextEdit::singleline(&mut self.report_target).desired_width(140.0));
        });
        if self.report_kind == "access" {
            ui.horizontal(|ui| {
                ui.label("To");
                ui.add(egui::TextEdit::singleline(&mut self.report_access_to).desired_width(140.0));
            });
        }
        ui.horizontal(|ui| {
            if ui.button("Generate").clicked() {
                self.generate_report();
            }
            if ui.button(self.language.t("save")).clicked() {
                self.save_report();
            }
            ui.add(egui::TextEdit::singleline(&mut self.report_save_path).desired_width(160.0));
        });
        egui::ScrollArea::vertical().max_height(180.0).id_salt("report-preview").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.report_content).desired_rows(10).desired_width(f32::INFINITY).interactive(false));
        });
        ui.horizontal(|ui| {
            ui.label("Chart");
            egui::ComboBox::from_id_salt("chart-format").selected_text(&self.report_chart_format).show_ui(ui, |ui| {
                for format in ["svg", "png"] {
                    ui.selectable_value(&mut self.report_chart_format, format.to_string(), format);
                }
            });
            ui.add(egui::DragValue::new(&mut self.report_width).range(1..=4096).prefix("w "));
            ui.add(egui::DragValue::new(&mut self.report_height).range(1..=4096).prefix("h "));
            if ui.button("Export chart").clicked() {
                self.export_chart();
            }
        });
        ui.label(&self.report_status);
    }

    fn format_import_report(&self, value: &serde_json::Value) -> String {
        let mut lines = Vec::new();
        let text = |value: &serde_json::Value, key: &str| value.get(key).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
        lines.push(format!("root: {}", text(value, "root")));
        lines.push(format!("main file: {}", text(value, "mainFile")));
        lines.push(format!("fidelity: {}", text(value, "fidelity")));
        if let Some(counts) = value.get("counts") {
            lines.push(format!(
                "objects: {} (importable {}), unknown items: {}",
                counts.get("objects").and_then(serde_json::Value::as_u64).unwrap_or(0),
                counts.get("importableObjects").and_then(serde_json::Value::as_u64).unwrap_or(0),
                counts.get("unknownItems").and_then(serde_json::Value::as_u64).unwrap_or(0)
            ));
        }
        if let Some(scenario) = value.get("scenario").filter(|scenario| scenario.is_object()) {
            lines.push(format!("scenario: {} (v{})", text(scenario, "name"), text(scenario, "version")));
        }
        if let Some(objects) = value.get("objects").and_then(serde_json::Value::as_array) {
            for object in objects {
                lines.push(format!(
                    "  {} [{}] importable={}",
                    text(object, "name"),
                    text(object, "kind"),
                    object.get("importable").and_then(serde_json::Value::as_bool).unwrap_or(false)
                ));
            }
        }
        if let Some(items) = value.get("unknownItems").and_then(serde_json::Value::as_array) {
            for item in items {
                lines.push(format!("  unknown {} [{}]: {}", text(item, "path"), text(item, "kind"), text(item, "reason")));
            }
        }
        if value.get("imported").and_then(serde_json::Value::as_bool).unwrap_or(false) {
            lines.push(format!("imported objects: {}", value.get("importedObjects").and_then(serde_json::Value::as_u64).unwrap_or(0)));
            if let Some(issues) = value.get("importIssues").and_then(serde_json::Value::as_array) {
                for issue in issues {
                    if let Some(issue) = issue.as_str() {
                        lines.push(format!("  issue: {issue}"));
                    }
                }
            }
        }
        lines.join("\n")
    }

    fn scan_stk_import(&mut self, import: bool) {
        let params = serde_json::json!({"path": self.stk_import_path, "import": import});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("scenario.import.sc", &params) {
            Ok(result) => {
                self.stk_import_report = self.format_import_report(&result);
                let objects = result.get("counts").and_then(|counts| counts.get("objects")).and_then(serde_json::Value::as_u64).unwrap_or(0);
                let fidelity = result.get("fidelity").and_then(serde_json::Value::as_str).unwrap_or("?");
                self.stk_import_status = if import {
                    format!(
                        "STK import: imported {} object(s), fidelity {fidelity}",
                        result.get("importedObjects").and_then(serde_json::Value::as_u64).unwrap_or(0)
                    )
                } else {
                    format!("STK import: scanned {objects} object(s), fidelity {fidelity}")
                };
            }
            Err(err) => {
                self.stk_import_report.clear();
                self.stk_import_status = format!("STK import failed: {err}");
            }
        }
    }

    fn refresh_kernels(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("kernel.list", &serde_json::Value::Null) {
            Ok(result) => {
                let mut lines = Vec::new();
                if let Some(kernels) = result.get("kernels").and_then(serde_json::Value::as_array) {
                    for kernel in kernels {
                        let path = kernel.get("path").and_then(serde_json::Value::as_str).unwrap_or("");
                        let kind = kernel.get("kind").and_then(serde_json::Value::as_str).unwrap_or("");
                        let bytes = kernel.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                        let segments = kernel.get("segments").and_then(serde_json::Value::as_array).map(Vec::len).unwrap_or(0);
                        lines.push(format!("{kind} · {path} · {bytes} bytes · {segments} segment(s)"));
                    }
                }
                self.kernel_list_text = if lines.is_empty() { "No kernels loaded".to_string() } else { lines.join("\n") };
                self.kernel_status = format!("Kernels: {}", result.get("count").and_then(serde_json::Value::as_u64).unwrap_or(0));
            }
            Err(err) => self.kernel_status = format!("Kernel list failed: {err}"),
        }
    }

    fn load_kernel(&mut self) {
        let params = serde_json::json!({"path": self.kernel_path});
        let status = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("kernel.load", &params) {
                Ok(result) => format!(
                    "Kernel loaded: {} ({})",
                    result.get("path").and_then(serde_json::Value::as_str).unwrap_or(""),
                    result.get("kind").and_then(serde_json::Value::as_str).unwrap_or("?")
                ),
                Err(err) => format!("Kernel load failed: {err}"),
            }
        };
        self.refresh_kernels();
        self.kernel_status = status;
    }

    fn query_kernel(&mut self) {
        let params = serde_json::json!({"target": self.kernel_target, "center": self.kernel_center, "et": self.kernel_et});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("kernel.state", &params) {
            Ok(result) => {
                let number = |key: &str| result.get(key).and_then(serde_json::Value::as_f64).unwrap_or(f64::NAN);
                self.kernel_state_text = format!(
                    "target {} center {} et {:.3}\nframe {} kernel {}\nx {:.6} y {:.6} z {:.6} km\nvx {:.9} vy {:.9} vz {:.9} km/s",
                    result.get("target").and_then(serde_json::Value::as_i64).unwrap_or(0),
                    result.get("center").and_then(serde_json::Value::as_i64).unwrap_or(0),
                    number("et"),
                    result.get("frame").and_then(serde_json::Value::as_i64).unwrap_or(0),
                    result.get("kernel").and_then(serde_json::Value::as_str).unwrap_or(""),
                    number("x"),
                    number("y"),
                    number("z"),
                    number("vx"),
                    number("vy"),
                    number("vz")
                );
                self.kernel_status = "Kernel state: ok".to_string();
            }
            Err(err) => {
                self.kernel_state_text.clear();
                self.kernel_status = format!("Kernel state failed: {err}");
            }
        }
    }

    fn draw_import(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("import_sc"));
        ui.horizontal(|ui| {
            ui.label("Path");
            ui.add(egui::TextEdit::singleline(&mut self.stk_import_path).desired_width(200.0));
        });
        ui.horizontal(|ui| {
            if ui.button("Scan").clicked() {
                self.scan_stk_import(false);
            }
            if ui.button("Import").clicked() {
                self.scan_stk_import(true);
            }
        });
        ui.label(&self.stk_import_status);
        egui::ScrollArea::vertical().max_height(160.0).id_salt("import-report").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.stk_import_report).desired_rows(8).desired_width(f32::INFINITY).interactive(false));
        });
    }

    fn draw_kernels(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("kernels"));
        ui.horizontal(|ui| {
            ui.label("Path");
            ui.add(egui::TextEdit::singleline(&mut self.kernel_path).desired_width(200.0));
            if ui.button(self.language.t("load")).clicked() {
                self.load_kernel();
            }
            if ui.button("Refresh").clicked() {
                self.refresh_kernels();
            }
        });
        ui.label(&self.kernel_status);
        egui::ScrollArea::vertical().max_height(90.0).id_salt("kernel-list").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.kernel_list_text).desired_rows(3).desired_width(f32::INFINITY).interactive(false));
        });
        ui.separator();
        ui.label("SPK state query");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut self.kernel_target).range(-1_000_000..=1_000_000).prefix("target "));
            ui.add(egui::DragValue::new(&mut self.kernel_center).range(-1_000_000..=1_000_000).prefix("center "));
            ui.add(egui::DragValue::new(&mut self.kernel_et).speed(1.0).prefix("et "));
            if ui.button("Query").clicked() {
                self.query_kernel();
            }
        });
        ui.add(egui::TextEdit::multiline(&mut self.kernel_state_text).desired_rows(4).desired_width(f32::INFINITY).interactive(false));
    }

    fn filtered_commands(&self) -> Vec<(String, String, String)> {
        let Ok(engine) = self.engine.lock() else {
            return Vec::new();
        };
        let query = self.palette_query.trim().to_ascii_lowercase();
        engine
            .commands()
            .iter()
            .filter(|command| {
                query.is_empty()
                    || command.id.to_ascii_lowercase().contains(&query)
                    || command.label.to_ascii_lowercase().contains(&query)
                    || command.menu.to_ascii_lowercase().contains(&query)
            })
            .map(|command| (command.id.to_string(), command.label.to_string(), command.menu.to_string()))
            .collect()
    }

    fn run_command(&mut self, id: &str) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let label = engine.commands().iter().find(|command| command.id == id).map(|command| command.label.to_string());
        match engine.execute(id, &serde_json::json!({})) {
            Ok(_) => {
                self.status = match label {
                    Some(label) => format!("Command: {label} ({id})"),
                    None => format!("Command: {id}"),
                }
            }
            Err(err) => self.status = format!("Command {id} failed: {err}"),
        }
    }

    fn about_lines(&self) -> Vec<String> {
        let command_count = self.engine.lock().map(|engine| engine.commands().len()).unwrap_or(0);
        vec![
            format!("STKCraft {}", env!("CARGO_PKG_VERSION")),
            format!("Commit: {}", option_env!("STKCRAFT_BUILD_SHA").unwrap_or("unknown")),
            format!("Build date: {}", option_env!("STKCRAFT_BUILD_DATE").unwrap_or("unknown")),
            format!("Profile: {}", if cfg!(debug_assertions) { "debug" } else { "release" }),
            format!("Target: {}-{}", std::env::consts::OS, std::env::consts::ARCH),
            format!("Commands: {command_count}"),
            format!("Theme: {} ({:?})", self.theme_pref.as_str(), theme::active()),
            match fonts::status() {
                Some(status) => format!(
                    "Fonts: ui={} · cjk={} · craft-fonts={} ({})",
                    status.ui.as_deref().unwrap_or("none"),
                    status.cjk.as_deref().unwrap_or("none"),
                    status.embedded,
                    if status.families.is_empty() { "none".to_string() } else { status.families.join(", ") }
                ),
                None => "Fonts: not installed".to_string(),
            },
        ]
    }

    fn draw_palette(&mut self, ctx: &egui::Context) {
        let title = self.language.t("command_palette").to_string();
        let hint = self.language.t("search_commands").to_string();
        let empty = self.language.t("no_commands").to_string();
        let commands = self.filtered_commands();
        let mut open = self.palette_open;
        let mut execute: Option<String> = None;
        egui::Window::new(title).open(&mut open).collapsible(false).default_width(560.0).show(ctx, |ui| {
            ui.label(hint);
            ui.add(egui::TextEdit::singleline(&mut self.palette_query).desired_width(f32::INFINITY).hint_text("id / label / menu"));
            ui.separator();
            egui::ScrollArea::vertical().max_height(320.0).id_salt("palette-results").show(ui, |ui| {
                if commands.is_empty() {
                    ui.label(empty);
                }
                for (id, label, menu) in &commands {
                    if ui.selectable_label(false, format!("{label}  [{id}]  · {menu}")).clicked() {
                        execute = Some(id.clone());
                    }
                }
            });
        });
        self.palette_open = open;
        if let Some(id) = execute {
            self.palette_open = false;
            self.run_command(&id);
        }
    }

    fn draw_about(&mut self, ctx: &egui::Context) {
        let title = self.language.t("about").to_string();
        let close = self.language.t("close").to_string();
        let lines = self.about_lines();
        let texture = self.brand_texture.clone();
        let mut open = self.about_open;
        let mut close_requested = false;
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            match &texture {
                Some(texture) => {
                    ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(56.0, 56.0)));
                    ui.separator();
                }
                None => {
                    icons::show(ui, icons::Icon::Brand, 48.0, Color32::from_rgb(120, 190, 240));
                    ui.separator();
                }
            }
            for line in &lines {
                ui.label(line);
            }
            ui.separator();
            if ui.button(close).clicked() {
                close_requested = true;
            }
        });
        self.about_open = open && !close_requested;
    }

    fn refresh_ai_status(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("ai.status", &serde_json::Value::Null) {
            Ok(result) => {
                self.ai_status = format!(
                    "AI: enabled={} provider={} model={} key={} standardsMounted={}",
                    result.get("enabled").and_then(serde_json::Value::as_bool).unwrap_or(false),
                    result.get("provider").and_then(serde_json::Value::as_str).unwrap_or("?"),
                    result.get("model").and_then(serde_json::Value::as_str).unwrap_or("?"),
                    result.get("keyAvailable").and_then(serde_json::Value::as_bool).unwrap_or(false),
                    result.get("standardsMounted").and_then(serde_json::Value::as_bool).unwrap_or(false),
                );
            }
            Err(err) => self.ai_status = format!("AI status failed: {err}"),
        }
    }

    fn enable_ai(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        engine.set_ai_enabled(true);
        self.ai_status = "AI: local mock enabled".to_string();
    }

    fn ask_ai(&mut self) {
        let params = serde_json::json!({"question": self.ai_question, "consent": self.ai_consent});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("ai.ask", &params) {
            Ok(result) => {
                self.ai_answer = result.get("text").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                let mut citations = Vec::new();
                if let Some(values) = result.get("citations").and_then(serde_json::Value::as_array) {
                    for citation in values {
                        let text = |key: &str| citation.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
                        citations.push(format!("{} — {} (v{}, license {})", text("title"), text("path"), text("version"), text("license")));
                    }
                }
                self.ai_status = format!("AI: mock answer, {} citation(s)", citations.len());
                self.ai_citations = citations.join("\n");
            }
            Err(err) => {
                self.ai_answer.clear();
                self.ai_citations.clear();
                self.ai_status = format!("AI failed: {err}");
            }
        }
    }

    fn mount_standards(&mut self) {
        let params = serde_json::json!({"path": self.standards_path});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("standards.mount", &params) {
            Ok(result) => {
                self.standards_status = format!(
                    "Standards: mounted {} document(s), {} skipped, root {}",
                    result.get("documents").and_then(serde_json::Value::as_u64).unwrap_or(0),
                    result.get("skipped").and_then(serde_json::Value::as_u64).unwrap_or(0),
                    result.get("root").and_then(serde_json::Value::as_str).unwrap_or(""),
                );
                self.standards_hits.clear();
                self.standards_selected = None;
                self.standards_result.clear();
            }
            Err(err) => self.standards_status = format!("Standards mount failed: {err}"),
        }
    }

    fn refresh_standards(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("standards.status", &serde_json::Value::Null) {
            Ok(result) => {
                self.standards_status = if result.get("mounted").and_then(serde_json::Value::as_bool).unwrap_or(false) {
                    format!(
                        "Standards: mounted {} document(s), {} terms, root {}",
                        result.get("documents").and_then(serde_json::Value::as_u64).unwrap_or(0),
                        result.get("terms").and_then(serde_json::Value::as_u64).unwrap_or(0),
                        result.get("root").and_then(serde_json::Value::as_str).unwrap_or(""),
                    )
                } else {
                    "Standards: not mounted".to_string()
                };
            }
            Err(err) => self.standards_status = format!("Standards status failed: {err}"),
        }
    }

    fn search_standards(&mut self) {
        let params = serde_json::json!({"query": self.standards_query, "limit": 8});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("standards.search", &params) {
            Ok(result) => {
                self.standards_hits.clear();
                if let Some(hits) = result.get("hits").and_then(serde_json::Value::as_array) {
                    for hit in hits {
                        let path = hit.get("path").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                        let title = hit.get("title").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                        let snippet = hit.get("snippet").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                        self.standards_hits.push((path, title, snippet));
                    }
                }
                self.standards_status = format!("Standards: {} hit(s)", self.standards_hits.len());
                if self.standards_selected.is_none() {
                    self.standards_selected = self.standards_hits.first().map(|hit| hit.0.clone());
                }
            }
            Err(err) => {
                self.standards_hits.clear();
                self.standards_status = format!("Standards search failed: {err}");
            }
        }
    }

    fn get_standard(&mut self) {
        let Some(path) = self.standards_selected.clone() else {
            self.standards_result = "Select a search hit first".to_string();
            return;
        };
        let params = serde_json::json!({"path": path});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("standards.get", &params) {
            Ok(result) => {
                let text = |key: &str| result.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
                let citation = result.get("citation").cloned().unwrap_or(serde_json::Value::Null);
                let cite = |key: &str| citation.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
                self.standards_result = format!(
                    "{} — {} (v{}, license {})\nCitation: {} · {} · sha256 {}\nExcerpt: {}",
                    text("title"),
                    text("path"),
                    text("version"),
                    text("license"),
                    cite("title"),
                    cite("path"),
                    cite("sha256"),
                    text("excerpt"),
                );
                self.standards_status = format!("Standards: loaded {}", text("path"));
            }
            Err(err) => {
                self.standards_result.clear();
                self.standards_status = format!("Standards get failed: {err}");
            }
        }
    }

    fn draw_ai(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("ai"));
        ui.label(&self.ai_status);
        if ui.button("Enable local mock AI").clicked() {
            self.enable_ai();
        }
        if ui.button("Refresh AI status").clicked() {
            self.refresh_ai_status();
        }
        ui.checkbox(&mut self.ai_consent, self.language.t("consent"));
        ui.horizontal(|ui| {
            ui.label(self.language.t("ask"));
            ui.add(egui::TextEdit::singleline(&mut self.ai_question).desired_width(180.0));
            if ui.button(self.language.t("ask")).clicked() {
                self.ask_ai();
            }
        });
        ui.label(self.language.t("answer"));
        egui::ScrollArea::vertical().max_height(120.0).id_salt("ai-answer").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.ai_answer).desired_rows(4).desired_width(f32::INFINITY).interactive(false));
        });
        ui.label(self.language.t("citations"));
        egui::ScrollArea::vertical().max_height(100.0).id_salt("ai-citations").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.ai_citations).desired_rows(3).desired_width(f32::INFINITY).interactive(false));
        });
    }

    fn draw_standards(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("standards"));
        ui.horizontal(|ui| {
            ui.label("Path");
            ui.add(egui::TextEdit::singleline(&mut self.standards_path).desired_width(180.0));
            if ui.button(self.language.t("mount")).clicked() {
                self.mount_standards();
            }
            if ui.button("Refresh").clicked() {
                self.refresh_standards();
            }
        });
        ui.label(&self.standards_status);
        ui.horizontal(|ui| {
            ui.label(self.language.t("search"));
            ui.add(egui::TextEdit::singleline(&mut self.standards_query).desired_width(160.0));
            if ui.button(self.language.t("search")).clicked() {
                self.search_standards();
            }
        });
        egui::ScrollArea::vertical().max_height(110.0).id_salt("standards-hits").show(ui, |ui| {
            for (path, title, snippet) in &self.standards_hits {
                let selected = self.standards_selected.as_deref() == Some(path.as_str());
                if ui.selectable_label(selected, format!("{title} — {path}")).clicked() {
                    self.standards_selected = Some(path.clone());
                }
                if !snippet.is_empty() {
                    ui.small(snippet);
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button(self.language.t("get")).clicked() {
                self.get_standard();
            }
        });
        egui::ScrollArea::vertical().max_height(160.0).id_salt("standards-result").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.standards_result).desired_rows(6).desired_width(f32::INFINITY).interactive(false));
        });
    }

    fn refresh_knowledge(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("knowledge.status", &serde_json::Value::Null) {
            Ok(result) => {
                let number = |key: &str| result.get(key).and_then(serde_json::Value::as_u64).unwrap_or(0);
                self.knowledge_status = format!(
                    "Knowledge: v{} · {} commands · {} objects · {} skills · {} formulas · {} docs",
                    number("knowledgeVersion"),
                    number("commands"),
                    number("objects"),
                    number("skills"),
                    number("formulas"),
                    number("docs"),
                );
            }
            Err(err) => self.knowledge_status = format!("Knowledge status failed: {err}"),
        }
    }

    fn search_knowledge(&mut self) {
        let params = serde_json::json!({"query": self.knowledge_query, "limit": 20});
        let mut auto_load: Option<String> = None;
        {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("knowledge.search", &params) {
                Ok(result) => {
                    self.knowledge_hits.clear();
                    if let Some(hits) = result.get("hits").and_then(serde_json::Value::as_array) {
                        for hit in hits {
                            let kind = hit.get("kind").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                            let id = hit.get("id").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                            let title = hit.get("title").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                            if auto_load.is_none() && matches!(kind.as_str(), "skill" | "object") {
                                auto_load = Some(id.clone());
                            }
                            self.knowledge_hits.push((kind, id, title));
                        }
                    }
                    let total = result.get("total").and_then(serde_json::Value::as_u64).unwrap_or(self.knowledge_hits.len() as u64);
                    self.knowledge_status = format!("Knowledge: {total} hit(s) for \"{}\"", self.knowledge_query);
                }
                Err(err) => {
                    self.knowledge_hits.clear();
                    self.knowledge_status = format!("Knowledge search failed: {err}");
                }
            }
        }
        if let Some(id) = auto_load {
            let summary = self.knowledge_status.clone();
            self.load_knowledge_skill(&id);
            if !self.knowledge_detail.is_empty() {
                self.knowledge_status = summary;
            }
        }
    }

    fn format_skill(&self, skill: &serde_json::Value) -> String {
        let text = |key: &str| skill.get(key).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
        let mut lines = Vec::new();
        lines.push(format!("{} — {} ({})", text("displayName"), text("id"), text("status")));
        lines.push(format!("Object type: {}", text("objectType")));
        if let Some(parents) = skill.get("parentTypes").and_then(serde_json::Value::as_array) {
            let names: Vec<String> = parents.iter().filter_map(|parent| parent.as_str().map(str::to_string)).collect();
            if !names.is_empty() {
                lines.push(format!("Parents: {}", names.join(", ")));
            }
        }
        lines.push("Commands:".to_string());
        if let Some(commands) = skill.get("commands").and_then(serde_json::Value::as_array) {
            for command in commands {
                let params: Vec<String> = command
                    .get("requiredParams")
                    .and_then(serde_json::Value::as_array)
                    .map(|values| values.iter().filter_map(|value| value.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                lines.push(format!(
                    "  {} — {} (readOnly={}, params=[{}])",
                    command.get("id").and_then(serde_json::Value::as_str).unwrap_or(""),
                    command.get("label").and_then(serde_json::Value::as_str).unwrap_or(""),
                    command.get("readOnly").and_then(serde_json::Value::as_bool).unwrap_or(true),
                    params.join(", ")
                ));
            }
        }
        lines.push("Properties:".to_string());
        if let Some(properties) = skill.get("properties").and_then(serde_json::Value::as_array) {
            for property in properties {
                let unit = property.get("unit").and_then(serde_json::Value::as_str).unwrap_or("");
                lines.push(format!(
                    "  {}: {} {} required={} — {}",
                    property.get("key").and_then(serde_json::Value::as_str).unwrap_or(""),
                    property.get("valueType").and_then(serde_json::Value::as_str).unwrap_or(""),
                    if unit.is_empty() { String::new() } else { format!("[{unit}]") },
                    property.get("required").and_then(serde_json::Value::as_bool).unwrap_or(false),
                    property.get("description").and_then(serde_json::Value::as_str).unwrap_or("")
                ));
            }
        }
        lines.push("Constraints:".to_string());
        if let Some(constraints) = skill.get("constraints").and_then(serde_json::Value::as_array) {
            for constraint in constraints {
                let fields: Vec<String> = constraint
                    .get("fields")
                    .and_then(serde_json::Value::as_array)
                    .map(|values| values.iter().filter_map(|value| value.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                lines.push(format!(
                    "  {} [{}] — {}",
                    constraint.get("kind").and_then(serde_json::Value::as_str).unwrap_or(""),
                    fields.join(", "),
                    constraint.get("description").and_then(serde_json::Value::as_str).unwrap_or("")
                ));
            }
        }
        lines.push("Formulas:".to_string());
        if let Some(formulas) = skill.get("formulas").and_then(serde_json::Value::as_array) {
            for formula in formulas {
                lines.push(format!(
                    "  {} — {}",
                    formula.get("id").and_then(serde_json::Value::as_str).unwrap_or(""),
                    formula.get("role").and_then(serde_json::Value::as_str).unwrap_or("")
                ));
            }
        }
        lines.push("Docs:".to_string());
        if let Some(docs) = skill.get("docs").and_then(serde_json::Value::as_array) {
            for doc in docs {
                let anchor = doc.get("anchor").and_then(serde_json::Value::as_str).unwrap_or("");
                lines.push(format!(
                    "  {} — {}{}",
                    doc.get("title").and_then(serde_json::Value::as_str).unwrap_or(""),
                    doc.get("path").and_then(serde_json::Value::as_str).unwrap_or(""),
                    if anchor.is_empty() { String::new() } else { format!("#{anchor}") }
                ));
            }
        }
        lines.join("\n")
    }

    fn load_knowledge_skill(&mut self, id: &str) {
        let params = serde_json::json!({"id": id});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("knowledge.skill", &params) {
            Ok(result) => {
                self.knowledge_detail = self.format_skill(&result);
                self.knowledge_status = format!("Knowledge: loaded {id}");
            }
            Err(err) => {
                self.knowledge_detail.clear();
                self.knowledge_status = format!("Knowledge skill failed: {err}");
            }
        }
    }

    fn draw_knowledge(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("knowledge"));
        ui.horizontal(|ui| {
            if ui.button("Refresh").clicked() {
                self.refresh_knowledge();
            }
            ui.label(&self.knowledge_status);
        });
        ui.horizontal(|ui| {
            ui.label(self.language.t("search"));
            ui.add(egui::TextEdit::singleline(&mut self.knowledge_query).desired_width(160.0));
            if ui.button(self.language.t("search")).clicked() {
                self.search_knowledge();
            }
        });
        let hits = self.knowledge_hits.clone();
        let mut selected_change: Option<String> = None;
        let mut load: Option<String> = None;
        egui::ScrollArea::vertical().max_height(110.0).id_salt("knowledge-hits").show(ui, |ui| {
            for (kind, id, title) in &hits {
                let selected = self.knowledge_selected.as_deref() == Some(id.as_str());
                if ui.selectable_label(selected, format!("[{kind}] {title} — {id}")).clicked() {
                    selected_change = Some(id.clone());
                    if matches!(kind.as_str(), "skill" | "object") {
                        load = Some(id.clone());
                    }
                }
            }
        });
        if let Some(id) = selected_change {
            self.knowledge_selected = Some(id);
        }
        if let Some(id) = load {
            self.load_knowledge_skill(&id);
        }
        ui.label(self.language.t("skill_details"));
        egui::ScrollArea::vertical().max_height(260.0).id_salt("knowledge-detail").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.knowledge_detail).desired_rows(12).desired_width(f32::INFINITY).interactive(false));
        });
    }

    fn draw_access(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("access"));
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            return;
        };
        let names: Vec<String> = scenario
            .satellites
            .iter()
            .map(|object| object.name.clone())
            .chain(scenario.facilities.iter().map(|object| object.name.clone()))
            .chain(scenario.sensors.iter().map(|object| object.name.clone()))
            .collect();
        if self.access_from.is_none() {
            self.access_from = scenario
                .facilities
                .first()
                .map(|object| object.name.clone())
                .or_else(|| scenario.satellites.first().map(|object| object.name.clone()));
        }
        if self.access_to.is_none() {
            self.access_to = scenario.satellites.first().map(|object| object.name.clone());
        }
        ui.horizontal(|ui| {
            ui.label("From");
            let mut from = self.access_from.clone();
            egui::ComboBox::from_id_salt("access-from").selected_text(from.clone().unwrap_or_else(|| "—".to_string())).show_ui(ui, |ui| {
                for name in &names {
                    ui.selectable_value(&mut from, Some(name.clone()), name);
                }
            });
            self.access_from = from;
        });
        ui.horizontal(|ui| {
            ui.label("To");
            let mut to = self.access_to.clone();
            egui::ComboBox::from_id_salt("access-to").selected_text(to.clone().unwrap_or_else(|| "—".to_string())).show_ui(ui, |ui| {
                for name in &names {
                    ui.selectable_value(&mut to, Some(name.clone()), name);
                }
            });
            self.access_to = to;
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.access_min_elevation_on, "min elevation");
            ui.add(egui::DragValue::new(&mut self.access_min_elevation).speed(0.5).suffix(" deg"));
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.access_range_on, "range");
            ui.add(egui::DragValue::new(&mut self.access_range_min).speed(10.0).prefix("min ").suffix(" km"));
            ui.add(egui::DragValue::new(&mut self.access_range_max).speed(10.0).prefix("max ").suffix(" km"));
        });
        ui.checkbox(&mut self.access_los, "line of sight (Earth occultation)");
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.access_cone_on, "cone");
            ui.add(egui::DragValue::new(&mut self.access_cone_half).speed(0.5).suffix(" deg half-angle"));
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.access_rect_on, "rect");
            ui.add(egui::DragValue::new(&mut self.access_rect_width).speed(0.5).suffix(" deg half-width"));
            ui.add(egui::DragValue::new(&mut self.access_rect_height).speed(0.5).suffix(" deg half-height"));
        });
        ui.checkbox(&mut self.access_tracking, "tracking");
        if ui.button("Compute access").clicked() {
            self.pending_access_compute = true;
        }
        ui.label(&self.access_status);
        for (index, (start, stop)) in self.access_windows.iter().enumerate().take(24) {
            let start_text = format_clock(scenario, stkcraft_time::TaiSeconds(scenario.epoch.0 + start * 60.0));
            let stop_text = format_clock(scenario, stkcraft_time::TaiSeconds(scenario.epoch.0 + stop * 60.0));
            ui.label(format!("#{} {} → {} ({:.1} min)", index + 1, start_text, stop_text, stop - start));
        }
    }

    fn remember_recent(&mut self, path: &Path) {
        let text = path.to_string_lossy().to_string();
        self.recent_projects.retain(|existing| existing != &text);
        self.recent_projects.insert(0, text);
        self.recent_projects.truncate(8);
    }

    fn select_first_satellite(&mut self) {
        let name = self
            .engine
            .lock()
            .ok()
            .and_then(|engine| engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())));
        self.selected = name;
    }

    fn new_scenario(&mut self) {
        let name = self.language.t("file_new").to_string();
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("scenario.new", &json!({"name": name})) {
            Ok(_) => {
                self.selected = None;
                self.dirty = false;
                self.save_path.clear();
                self.status = self.language.t("file_new").to_string();
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("file_new")),
        }
    }

    fn sample_scenario(&mut self) {
        let result = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            engine.execute("scenario.demo", &Default::default()).or_else(|_| engine.execute("scenario.sample", &Default::default()))
        };
        match result {
            Ok(_) => {
                self.select_first_satellite();
                self.dirty = false;
                self.status = self.language.t("sample").to_string();
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("sample")),
        }
    }

    fn open_path(&mut self, path: &std::path::Path) {
        let result = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            engine.execute("scenario.load", &json!({"path": path.to_string_lossy()}))
        };
        match result {
            Ok(_) => {
                self.select_first_satellite();
                self.dirty = false;
                self.save_path = path.to_string_lossy().to_string();
                self.remember_recent(path);
                self.status = format!("{} {}", self.language.t("open"), path.display());
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("open")),
        }
    }

    fn save_to_path(&mut self, path: &std::path::Path) {
        let result = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            engine.execute("scenario.save", &json!({"path": path.to_string_lossy()}))
        };
        match result {
            Ok(result) => {
                self.save_path = path.to_string_lossy().to_string();
                self.remember_recent(path);
                self.dirty = false;
                self.status = format!(
                    "{} {} ({} bytes)",
                    self.language.t("saved"),
                    path.display(),
                    result.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0)
                );
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("save")),
        }
    }

    fn save_current(&mut self) {
        let path = self.save_path.trim().to_string();
        if path.is_empty() {
            self.save_as_dialog();
        } else {
            self.save_to_path(std::path::Path::new(&path));
        }
    }

    fn open_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("STKCraft", &["stkcraft"]).pick_file() {
            self.request_file(PendingFile::Open(path));
        }
    }

    fn save_as_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("STKCraft", &["stkcraft"]).save_file() {
            self.request_file(PendingFile::SaveAs(path));
        }
    }

    fn request_file(&mut self, action: PendingFile) {
        self.pending_file = Some(action);
    }

    fn run_file_action(&mut self, action: PendingFile) {
        match action {
            PendingFile::New => self.new_scenario(),
            PendingFile::Sample => self.sample_scenario(),
            PendingFile::OpenDialog => self.open_dialog(),
            PendingFile::Open(path) => self.open_path(&path),
            PendingFile::Save => self.save_current(),
            PendingFile::SaveAsDialog => self.save_as_dialog(),
            PendingFile::SaveAs(path) => self.save_to_path(&path),
        }
    }

    fn request_object_action(&mut self, action: ObjectAction) {
        self.pending_object = Some(action);
    }

    fn apply_object_action(&mut self, action: ObjectAction) {
        match action {
            ObjectAction::Create(kind) => self.create_dialog = Some(CreateDialog::new(kind)),
            ObjectAction::Rename(name) => {
                self.rename_new_name = name.clone();
                self.rename_target = Some(name);
            }
            ObjectAction::Delete(name) => {
                let Ok(mut engine) = self.engine.lock() else {
                    return;
                };
                match engine.execute("object.delete", &json!({"name": name})) {
                    Ok(_) => {
                        self.dirty = true;
                        if self.selected.as_deref() == Some(name.as_str()) {
                            self.selected = None;
                        }
                        self.hidden.remove(&name);
                        self.status = format!("{} {}", self.language.t("delete"), name);
                    }
                    Err(err) => self.status = format!("{}: {err}", self.language.t("delete")),
                }
            }
            ObjectAction::ToggleHidden(name) => {
                if self.hidden.contains(&name) {
                    self.hidden.remove(&name);
                } else {
                    self.hidden.insert(name);
                }
            }
        }
    }

    fn apply_create_dialog(&mut self) {
        let Some(dialog) = self.create_dialog.clone() else {
            return;
        };
        let (id, params) = match dialog.kind {
            CreateKind::Satellite => ("object.create.satellite", json!({"name": dialog.name, "tle": [dialog.tle1, dialog.tle2]})),
            CreateKind::Facility => {
                ("object.create.facility", json!({"name": dialog.name, "lat": dialog.lat, "lon": dialog.lon, "height": dialog.height}))
            }
            CreateKind::Target => {
                ("object.create.target", json!({"name": dialog.name, "lat": dialog.lat, "lon": dialog.lon, "height": dialog.height}))
            }
            CreateKind::Sensor => (
                "object.create.sensor",
                json!({"name": dialog.name, "parent": dialog.parent, "halfAngleDeg": dialog.half, "azDeg": dialog.az, "elDeg": dialog.el}),
            ),
        };
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute(id, &params) {
            Ok(_) => {
                self.selected = Some(dialog.name.clone());
                self.dirty = true;
                self.create_dialog = None;
                self.status = format!("{} {}", self.language.t("create"), dialog.name);
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("create_object")),
        }
    }

    fn apply_rename(&mut self) {
        let Some(name) = self.rename_target.clone() else {
            return;
        };
        let new_name = self.rename_new_name.trim().to_string();
        if new_name.is_empty() {
            self.status = format!("{}: empty", self.language.t("rename"));
            return;
        }
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("object.rename", &json!({"name": name, "newName": new_name})) {
            Ok(_) => {
                if self.selected.as_deref() == Some(name.as_str()) {
                    self.selected = Some(new_name.clone());
                }
                self.hidden.remove(&name);
                self.rename_target = None;
                self.dirty = true;
                self.status = format!("{} {}", self.language.t("rename"), new_name);
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("rename")),
        }
    }

    fn ensure_brand(&mut self, ctx: &egui::Context) {
        if self.brand_texture.is_none() {
            if let Some(image) = &self.brand_image {
                self.brand_texture = Some(ctx.load_texture("stkcraft-albatross", brand::color_image(image), egui::TextureOptions::LINEAR));
            }
        }
        if !self.brand_icon_sent {
            if let Some(image) = &self.brand_image {
                let icon = std::sync::Arc::new(brand::icon_data(image));
                ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(icon)));
                self.brand_icon_sent = true;
            }
        }
    }

    fn draw_welcome(&mut self, ui: &mut egui::Ui) {
        let mut new_clicked = false;
        let mut open_clicked = false;
        let mut sample_clicked = false;
        let mut open_recent: Option<String> = None;
        ui.add_space(24.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(230.0);
                if let Some(texture) = &self.brand_texture {
                    ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(72.0, 72.0)));
                } else {
                    icons::show(ui, icons::Icon::Brand, 64.0, Color32::from_rgb(120, 190, 240));
                }
                ui.add_space(8.0);
                ui.heading(egui::RichText::new("STKCraft").size(30.0));
                ui.label(egui::RichText::new(self.language.t("brand_tagline")).size(13.0).color(Color32::from_rgb(150, 175, 200)));
            });
            ui.add_space(28.0);
            ui.vertical(|ui| {
                ui.heading(egui::RichText::new(self.language.t("welcome_title")).size(24.0));
                ui.label(self.language.t("welcome_hint"));
                ui.add_space(12.0);
                ui.horizontal_top(|ui| {
                    let cards = [
                        ("new", "new_tagline", icons::Icon::Add, &mut new_clicked),
                        ("open", "open_tagline", icons::Icon::Facility, &mut open_clicked),
                        ("sample", "sample_tagline", icons::Icon::Satellite, &mut sample_clicked),
                    ];
                    for (title_key, desc_key, icon, clicked) in cards {
                        egui::Frame::group(ui.style()).inner_margin(12.0).show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(150.0);
                                icons::show(ui, icon, 26.0, Color32::from_rgb(130, 190, 235));
                                ui.add_space(4.0);
                                ui.heading(egui::RichText::new(self.language.t(title_key)).size(18.0));
                                ui.label(egui::RichText::new(self.language.t(desc_key)).small().color(Color32::from_rgb(150, 175, 200)));
                                ui.add_space(4.0);
                                if ui.button(self.language.t(title_key)).clicked() {
                                    *clicked = true;
                                }
                            });
                        });
                    }
                });
            });
            ui.add_space(28.0);
            ui.vertical(|ui| {
                ui.set_width(210.0);
                ui.label(egui::RichText::new(self.language.t("capabilities")).strong());
                for cap in ["cap_ccsds", "cap_spice", "cap_access", "cap_ai"] {
                    ui.label(format!("· {}", self.language.t(cap)));
                }
                ui.add_space(12.0);
                ui.label(egui::RichText::new(self.language.t("recent")).strong());
                if self.recent_projects.is_empty() {
                    ui.label(egui::RichText::new("—").weak());
                }
                for path in self.recent_projects.clone().into_iter().take(5) {
                    if ui.link(path.clone()).clicked() {
                        open_recent = Some(path);
                    }
                }
            });
        });
        if new_clicked {
            self.request_file(PendingFile::New);
        }
        if open_clicked {
            self.request_file(PendingFile::OpenDialog);
        }
        if sample_clicked {
            self.request_file(PendingFile::Sample);
        }
        if let Some(path) = open_recent {
            self.request_file(PendingFile::Open(Path::new(&path).to_path_buf()));
        }
    }

    fn draw_canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, egui::Sense::drag());
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll.abs() > 0.0 {
                self.camera.zoom_by(scroll * 0.02);
            }
        }
        if response.dragged_by(egui::PointerButton::Secondary) {
            let delta = response.drag_delta();
            self.camera.pan_by(delta.x, delta.y);
        } else if response.dragged_by(egui::PointerButton::Primary) && self.view == View::Globe {
            let delta = response.drag_delta();
            self.camera.drag(delta.x, delta.y);
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 10, 16));
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                self.language.t("no_scenario"),
                FontId::proportional(18.0),
                Color32::from_rgb(160, 180, 200),
            );
            return;
        };
        let mut filtered: Option<Scenario> = None;
        if !self.hidden.is_empty() {
            let mut visible = scenario.clone();
            for name in &self.hidden {
                let _ = visible.remove_object(name);
            }
            filtered = Some(visible);
        }
        let scenario: &Scenario = filtered.as_ref().map_or(scenario, |visible| visible);
        let width = rect.width().max(1.0) as u32;
        let height = rect.height().max(1.0) as u32;
        let overlay = self.access_overlay();
        let options =
            SceneOptions { selected: self.selected.clone(), label_avoidance: true, scale_and_axes: true, frame_selected: self.frame_selected };
        self.frame_selected = false;
        let scene = match self.view {
            View::Globe => {
                build_scene_with_options(scenario, engine.minutes, self.camera, self.display_frame, self.central_body, &options, width, height)
            }
            View::Map => build_map_with_options(scenario, engine.minutes, width, height, &options),
            View::Galaxy => build_milky_way_view(scenario, engine.minutes, width, height),
        };
        self.notes = scene.notes.clone();
        let mut textures: Vec<(egui::TextureId, egui::Rect, bool)> = Vec::new();
        for image in &scene.images {
            if image.image_width == 0 || image.image_height == 0 || image.rgba.len() < 4 {
                continue;
            }
            let key = scene_image_key(image);
            let texture_id = match self.image_textures.get(&key) {
                Some(handle) => handle.id(),
                None => {
                    let color = scene_image_texture(image);
                    let handle = ui.ctx().load_texture(format!("scene-image-{key}"), color, egui::TextureOptions::LINEAR);
                    let id = handle.id();
                    if self.image_textures.len() >= 24 {
                        self.image_textures.clear();
                    }
                    self.image_textures.insert(key, handle);
                    id
                }
            };
            let target = egui::Rect::from_min_size(rect.min + egui::vec2(image.x, image.y), egui::vec2(image.width, image.height));
            textures.push((texture_id, target, image.background));
        }
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        for (texture, target, background) in &textures {
            if *background {
                painter.image(*texture, *target, uv, Color32::WHITE);
            }
        }
        for star in &scene.stars {
            painter.circle_filled(
                egui::pos2(rect.min.x + star.x, rect.min.y + star.y),
                star.radius,
                Color32::from_rgb(star.color[0], star.color[1], star.color[2]),
            );
        }
        for disk in &scene.disks {
            painter.circle_filled(
                egui::pos2(rect.min.x + disk.x, rect.min.y + disk.y),
                disk.radius,
                Color32::from_rgb(disk.color[0], disk.color[1], disk.color[2]),
            );
        }
        for (texture, target, background) in &textures {
            if !*background {
                painter.image(*texture, *target, uv, Color32::WHITE);
            }
        }
        for line in &scene.lines {
            let color = Color32::from_rgb(line.color[0], line.color[1], line.color[2]);
            let stroke = Stroke::new(line.width.max(1.0), color);
            for pair in line.points.windows(2) {
                if let [a, b] = pair {
                    painter.line_segment([egui::pos2(rect.min.x + a.0, rect.min.y + a.1), egui::pos2(rect.min.x + b.0, rect.min.y + b.1)], stroke);
                }
            }
        }
        for point in &scene.points {
            let color = Color32::from_rgb(point.color[0], point.color[1], point.color[2]);
            let center = egui::pos2(rect.min.x + point.x, rect.min.y + point.y);
            painter.circle_filled(center, point.radius, color);
            painter.circle_stroke(center, point.radius + 1.5, Stroke::new(1.0, Color32::from_rgb(235, 245, 255)));
        }
        let selected_position = self.selected.as_deref().and_then(|name| match self.view {
            View::Globe => object_screen_position_in_frame(scenario, name, engine.minutes, self.camera, self.display_frame, width, height),
            View::Map => map_object_position(scenario, name, engine.minutes, width, height),
            View::Galaxy => None,
        });
        let mut seen_labels: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let astronomy = !matches!(self.central_body, CentralBody::Earth | CentralBody::Moon | CentralBody::Sun) && self.view == View::Globe;
        for label in &scene.labels {
            if !seen_labels.insert(label.text.as_str()) {
                continue;
            }
            if astronomy && self.camera.zoom < 0.9 && (label.text.contains("approx") || label.text.contains("近似")) {
                continue;
            }
            if let (Some(name), Some((sx, sy))) = (self.selected.as_deref(), selected_position) {
                if label.text == name {
                    painter.line_segment(
                        [egui::pos2(rect.min.x + label.x, rect.min.y + label.y), egui::pos2(rect.min.x + sx, rect.min.y + sy)],
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(200, 210, 225, 120)),
                    );
                }
            }
            painter.text(
                egui::pos2(rect.min.x + label.x, rect.min.y + label.y),
                Align2::LEFT_BOTTOM,
                &label.text,
                FontId::proportional(12.0),
                Color32::from_rgb(label.color[0], label.color[1], label.color[2]),
            );
        }
        if let Some(access) = overlay.as_ref().filter(|access| access.active_at(engine.minutes)) {
            let from = match self.view {
                View::Globe => {
                    object_screen_position_in_frame(scenario, &access.from, engine.minutes, self.camera, self.display_frame, width, height)
                }
                View::Map => map_object_position(scenario, &access.from, engine.minutes, width, height),
                View::Galaxy => None,
            };
            let to = match self.view {
                View::Globe => object_screen_position_in_frame(scenario, &access.to, engine.minutes, self.camera, self.display_frame, width, height),
                View::Map => map_object_position(scenario, &access.to, engine.minutes, width, height),
                View::Galaxy => None,
            };
            if let (Some(from), Some(to)) = (from, to) {
                let color = Color32::from_rgb(access.color[0], access.color[1], access.color[2]);
                painter.line_segment(
                    [egui::pos2(rect.min.x + from.0, rect.min.y + from.1), egui::pos2(rect.min.x + to.0, rect.min.y + to.1)],
                    Stroke::new(2.0, color),
                );
                painter.text(
                    egui::pos2(rect.min.x + 0.5 * (from.0 + to.0) + 6.0, rect.min.y + 0.5 * (from.1 + to.1) - 6.0),
                    Align2::LEFT_BOTTOM,
                    "ACCESS",
                    FontId::proportional(11.0),
                    color,
                );
            }
        }
        if let Some(name) = self.selected.as_deref() {
            let position = match self.view {
                View::Globe => object_screen_position_in_frame(scenario, name, engine.minutes, self.camera, self.display_frame, width, height),
                View::Map => map_object_position(scenario, name, engine.minutes, width, height),
                View::Galaxy => None,
            };
            if let Some((x, y)) = position {
                painter.circle_stroke(egui::pos2(rect.min.x + x, rect.min.y + y), 9.0, Stroke::new(2.0, Color32::WHITE));
            }
        }
        if self.view == View::Globe {
            painter.text(
                egui::pos2(rect.right() - 10.0, rect.bottom() - 8.0),
                Align2::RIGHT_BOTTOM,
                self.language.t("canvas_hint"),
                FontId::proportional(11.0),
                Color32::from_rgb(110, 135, 160),
            );
        }
        let mut note_y = rect.top() + 10.0;
        for note in &self.notes {
            painter.text(
                egui::pos2(rect.left() + 12.0, note_y),
                Align2::LEFT_TOP,
                note,
                FontId::proportional(11.0),
                Color32::from_rgb(220, 175, 120),
            );
            note_y += 14.0;
        }
    }

    fn draw_tree(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("scenario_tree"));
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            ui.label("No scenario loaded");
            return;
        };
        ui.label(&scenario.name);
        ui.separator();
        egui::CollapsingHeader::new(self.language.t("solar_system")).default_open(false).show(ui, |ui| {
            let mut choose: Option<CentralBody> = None;
            ui.label(self.language.t("star"));
            if ui.selectable_label(self.central_body == CentralBody::Sun, self.language.t("body_sun_system")).clicked() {
                choose = Some(CentralBody::Sun);
            }
            ui.label(self.language.t("planets"));
            for spec in BodyCatalog::planets() {
                let Some(candidate) = CentralBody::from_id(spec.id) else { continue };
                if ui.selectable_label(self.central_body == candidate, body_spec_text(self.language, spec)).clicked() {
                    choose = Some(candidate);
                }
            }
            ui.label(self.language.t("dwarf_planets"));
            for spec in BodyCatalog::dwarf_planets() {
                let Some(candidate) = CentralBody::from_id(spec.id) else { continue };
                if ui.selectable_label(self.central_body == candidate, body_spec_text(self.language, spec)).clicked() {
                    choose = Some(candidate);
                }
            }
            ui.label(self.language.t("moons"));
            for spec in BodyCatalog::satellites() {
                let Some(candidate) = CentralBody::from_id(spec.id) else { continue };
                if ui.selectable_label(self.central_body == candidate, body_spec_text(self.language, spec)).clicked() {
                    choose = Some(candidate);
                }
            }
            if let Some(body) = choose {
                self.pending_body = Some(body);
            }
        });
        ui.separator();
        let rows = object_tree(scenario);
        let mut current_group: Option<ObjectKind> = None;
        for row in &rows {
            if row.depth == 0 && current_group != Some(row.kind) {
                current_group = Some(row.kind);
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} ({})",
                        kind_label(self.language, row.kind),
                        rows.iter().filter(|candidate| candidate.depth == 0 && candidate.kind == row.kind).count()
                    ))
                    .strong(),
                );
            }
            let name = row.name.clone();
            let hidden = self.hidden.contains(&name);
            let mut context_action: Option<ObjectAction> = None;
            let mut toggle = false;
            ui.horizontal(|ui| {
                ui.add_space(16.0 * row.depth as f32);
                let eye = if hidden { icons::Icon::Hidden } else { icons::Icon::Visible };
                if icons::button(ui, eye, 16.0, self.language.t(if hidden { "show" } else { "hide" })).clicked() {
                    toggle = true;
                }
                let color = Color32::from_rgb(kind_color(row.kind)[0], kind_color(row.kind)[1], kind_color(row.kind)[2]);
                icons::show(ui, icons::kind_icon(row.kind), 16.0, color);
                let label = match row.propagator {
                    Some(propagator) => format!("{} [{}]", row.name, propagator.as_str()),
                    None => row.name.clone(),
                };
                let text = if hidden { egui::RichText::new(label).weak() } else { egui::RichText::new(label) };
                let response = ui.selectable_label(self.selected.as_deref() == Some(name.as_str()), text);
                if response.clicked() {
                    self.selected = Some(name.clone());
                }
                response.context_menu(|ui| {
                    if ui.button(self.language.t("create_satellite")).clicked() {
                        context_action = Some(ObjectAction::Create(CreateKind::Satellite));
                        ui.close();
                    }
                    if ui.button(self.language.t("create_facility")).clicked() {
                        context_action = Some(ObjectAction::Create(CreateKind::Facility));
                        ui.close();
                    }
                    if ui.button(self.language.t("create_target")).clicked() {
                        context_action = Some(ObjectAction::Create(CreateKind::Target));
                        ui.close();
                    }
                    if ui.button(self.language.t("create_sensor")).clicked() {
                        context_action = Some(ObjectAction::Create(CreateKind::Sensor));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(self.language.t("rename")).clicked() {
                        context_action = Some(ObjectAction::Rename(name.clone()));
                        ui.close();
                    }
                    if ui.button(self.language.t("delete")).clicked() {
                        context_action = Some(ObjectAction::Delete(name.clone()));
                        ui.close();
                    }
                    if ui.button(self.language.t(if hidden { "show" } else { "hide" })).clicked() {
                        context_action = Some(ObjectAction::ToggleHidden(name.clone()));
                        ui.close();
                    }
                });
            });
            if toggle {
                self.hidden.remove(&name);
                if !hidden {
                    self.hidden.insert(name.clone());
                }
            }
            if let Some(action) = context_action {
                self.pending_object = Some(action);
            }
        }
    }

    fn draw_properties(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("properties"));
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            ui.label("No scenario loaded");
            return;
        };
        egui::CollapsingHeader::new(self.language.t("scenario_props")).default_open(false).show(ui, |ui| {
            ui.label(format!("{}: {}", self.language.t("name"), scenario.name));
            ui.label(format!("{}: {}", self.language.t("clock"), format_clock(scenario, engine_tai(&engine))));
            ui.label(format!("{}: {}", self.language.t("start"), scenario.start.0));
            ui.label(format!("{}: {:.1} min", self.language.t("duration"), (scenario.stop.0 - scenario.start.0) / 60.0));
            ui.label(format!("{}: {}", self.language.t("central_body"), self.central_body.as_str()));
            ui.label(format!("{}: {}", self.language.t("display_frame"), self.display_frame.as_str()));
            ui.label(format!(
                "{}: {}  {}: {}",
                self.language.t("units_label"),
                scenario.display.length_unit.symbol(),
                self.language.t("time_label"),
                scenario.display.time_format.as_str()
            ));
            ui.label(format!("{}: {} v{}", self.language.t("policy"), scenario.policy_id, scenario.policy_version));
            for note in &self.notes {
                ui.colored_label(Color32::from_rgb(220, 175, 120), note);
            }
        });
        ui.separator();
        let Some(name) = self.selected.clone() else {
            ui.label(egui::RichText::new(self.language.t("empty_hint")).color(Color32::from_rgb(150, 175, 200)));
            let add_label = self.language.t("add");
            ui.menu_button(add_label, |ui| {
                if ui.button(self.language.t("create_satellite")).clicked() {
                    self.pending_object = Some(ObjectAction::Create(CreateKind::Satellite));
                    ui.close();
                }
                if ui.button(self.language.t("create_facility")).clicked() {
                    self.pending_object = Some(ObjectAction::Create(CreateKind::Facility));
                    ui.close();
                }
                if ui.button(self.language.t("create_target")).clicked() {
                    self.pending_object = Some(ObjectAction::Create(CreateKind::Target));
                    ui.close();
                }
                if ui.button(self.language.t("create_sensor")).clicked() {
                    self.pending_object = Some(ObjectAction::Create(CreateKind::Sensor));
                    ui.close();
                }
            });
            return;
        };
        let Some(object) = scenario.object(&name) else {
            ui.label("Selected object is gone");
            return;
        };
        ui.label(egui::RichText::new(format!("{}  ({})", object.name(), kind_text(self.language, object.kind()))).strong());
        ui.separator();
        if self.edit_for.as_deref() != Some(object.name()) {
            self.edit_for = Some(object.name().to_string());
            match object {
                ObjectRef::Facility(facility) => {
                    self.edit.lat = facility.lat_deg;
                    self.edit.lon = facility.lon_deg;
                    self.edit.height = facility.height_km;
                    self.edit.mask = facility.elevation_mask_deg;
                }
                ObjectRef::Target(target) => {
                    self.edit.lat = target.lat_deg;
                    self.edit.lon = target.lon_deg;
                    self.edit.height = target.height_km;
                    self.edit.mask = target.elevation_mask_deg;
                }
                ObjectRef::Sensor(sensor) => {
                    match &sensor.fov {
                        SensorFov::Cone { half_angle_deg } => {
                            self.edit.rect = false;
                            self.edit.half = *half_angle_deg;
                        }
                        SensorFov::Rectangular { half_width_deg, half_height_deg } => {
                            self.edit.rect = true;
                            self.edit.half_w = *half_width_deg;
                            self.edit.half_h = *half_height_deg;
                        }
                    }
                    match &sensor.boresight {
                        Boresight::Fixed { az_deg, el_deg } => {
                            self.edit.tracking = false;
                            self.edit.az = *az_deg;
                            self.edit.el = *el_deg;
                        }
                        Boresight::Tracking { target } => {
                            self.edit.tracking = true;
                            self.edit.target = target.clone();
                        }
                    }
                }
                ObjectRef::Satellite(_) => {}
            }
        }
        match object {
            ObjectRef::Satellite(satellite) => {
                let orbit = satellite.orbit_summary();
                ui.label(format!("{}: {:.3} deg", self.language.t("inclination"), orbit.inclination_deg));
                ui.label(format!("{}: {:.3} deg", self.language.t("raan"), orbit.raan_deg));
                ui.label(format!("{}: {:.6}", self.language.t("eccentricity"), orbit.eccentricity));
                ui.label(format!("{}: {:.3} min", self.language.t("period"), orbit.period_minutes));
                ui.label(format!("{}: {}", self.language.t("semi_major"), format_length(scenario, orbit.semi_major_axis_km)));
                if let Ok(position) = scenario.state_eci(&satellite.name, engine.minutes) {
                    ui.label(format!("{}: {}", self.language.t("radius"), format_length(scenario, position.norm())));
                }
                ui.separator();
                ui.label(format!("{}: {}", self.language.t("propagator"), satellite.propagator.as_str()));
                let mut propagator = satellite.propagator;
                egui::ComboBox::from_id_salt("propagator").selected_text(propagator.as_str()).show_ui(ui, |ui| {
                    for candidate in [Propagator::Sgp4, Propagator::TwoBody, Propagator::J2, Propagator::J4, Propagator::Hpop] {
                        ui.selectable_value(&mut propagator, candidate, candidate.as_str());
                    }
                });
                if propagator != satellite.propagator {
                    self.pending_propagator = Some((satellite.name.clone(), propagator));
                }
                match satellite.hpop {
                    Some(hpop) => ui.label(format!(
                        "HPOP: degree {}, drag {}, srp {}, 3rd body {}, step {:.1} s",
                        hpop.gravity_degree, hpop.drag, hpop.srp, hpop.third_body, hpop.step_seconds
                    )),
                    None if satellite.propagator == Propagator::Hpop => ui.label("HPOP: defaults (degree 8, step 60 s)"),
                    None => ui.label(self.language.t("hpop_none")),
                };
            }
            ObjectRef::Facility(facility) => {
                ui.label(format!("height: {}", format_length(scenario, facility.height_km)));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.edit.lat).speed(0.001).prefix("lat ").suffix(" deg"));
                    ui.add(egui::DragValue::new(&mut self.edit.lon).speed(0.001).prefix("lon ").suffix(" deg"));
                });
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.edit.height).speed(0.01).prefix("h ").suffix(" km"));
                    ui.add(egui::DragValue::new(&mut self.edit.mask).speed(0.1).prefix("mask ").suffix(" deg"));
                });
                if ui.button("Apply facility").clicked() {
                    self.pending_edit = Some(PendingEdit::Facility {
                        name: facility.name.clone(),
                        lat: self.edit.lat,
                        lon: self.edit.lon,
                        height: self.edit.height,
                        mask: self.edit.mask,
                    });
                }
            }
            ObjectRef::Target(target) => {
                ui.label(format!("height: {}", format_length(scenario, target.height_km)));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.edit.lat).speed(0.001).prefix("lat ").suffix(" deg"));
                    ui.add(egui::DragValue::new(&mut self.edit.lon).speed(0.001).prefix("lon ").suffix(" deg"));
                });
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.edit.height).speed(0.01).prefix("h ").suffix(" km"));
                    ui.add(egui::DragValue::new(&mut self.edit.mask).speed(0.1).prefix("mask ").suffix(" deg"));
                });
                if ui.button("Apply target").clicked() {
                    self.pending_edit = Some(PendingEdit::Target {
                        name: target.name.clone(),
                        lat: self.edit.lat,
                        lon: self.edit.lon,
                        height: self.edit.height,
                        mask: self.edit.mask,
                    });
                }
            }
            ObjectRef::Sensor(sensor) => {
                ui.label(format!("parent: {}", sensor.parent));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.edit.rect, false, "Cone");
                    ui.selectable_value(&mut self.edit.rect, true, "Rectangular");
                });
                if self.edit.rect {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.half_w).speed(0.1).prefix("half width ").suffix(" deg"));
                        ui.add(egui::DragValue::new(&mut self.edit.half_h).speed(0.1).prefix("half height ").suffix(" deg"));
                    });
                } else {
                    ui.add(egui::DragValue::new(&mut self.edit.half).speed(0.1).prefix("half angle ").suffix(" deg"));
                }
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.edit.tracking, false, "Fixed boresight");
                    ui.selectable_value(&mut self.edit.tracking, true, "Tracking");
                });
                if self.edit.tracking {
                    let targets: Vec<String> = scenario
                        .satellites
                        .iter()
                        .map(|object| object.name.clone())
                        .chain(scenario.facilities.iter().map(|object| object.name.clone()))
                        .chain(scenario.targets.iter().map(|object| object.name.clone()))
                        .collect();
                    egui::ComboBox::from_id_salt("tracking-target").selected_text(self.edit.target.clone()).show_ui(ui, |ui| {
                        for name in &targets {
                            ui.selectable_value(&mut self.edit.target, name.clone(), name);
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.edit.az).speed(0.1).prefix("az ").suffix(" deg"));
                        ui.add(egui::DragValue::new(&mut self.edit.el).speed(0.1).prefix("el ").suffix(" deg"));
                    });
                }
                if ui.button("Apply sensor").clicked() {
                    self.pending_edit = Some(PendingEdit::Sensor {
                        name: sensor.name.clone(),
                        rect: self.edit.rect,
                        half: self.edit.half,
                        half_w: self.edit.half_w,
                        half_h: self.edit.half_h,
                        tracking: self.edit.tracking,
                        target: self.edit.target.clone(),
                        az: self.edit.az,
                        el: self.edit.el,
                    });
                }
            }
        }
    }

    fn draw_legend(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("legend"));
        let Ok(engine) = self.engine.lock() else {
            return;
        };
        let Some(scenario) = &engine.scenario else {
            return;
        };
        for kind in [ObjectKind::Satellite, ObjectKind::Facility, ObjectKind::Target, ObjectKind::Sensor] {
            ui.label(egui::RichText::new(kind_label(self.language, kind)).strong());
            let names: Vec<(String, [u8; 3])> = match kind {
                ObjectKind::Satellite => scenario.satellites.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Facility => scenario.facilities.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Target => scenario.targets.iter().map(|object| (object.name.clone(), object.color)).collect(),
                ObjectKind::Sensor => scenario.sensors.iter().map(|object| (object.name.clone(), object.color)).collect(),
            };
            if names.is_empty() {
                ui.label(egui::RichText::new(format!("  {}", self.language.t("none"))).weak());
            }
            for (name, color) in names {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(color[0], color[1], color[2]));
                    if ui.selectable_label(self.selected.as_deref() == Some(name.as_str()), &name).clicked() {
                        self.selected = Some(name.clone());
                    }
                });
            }
        }
    }
}

impl StkApp {
    /// Draw the whole shell into a root Ui (also used by the headless test).
    fn draw_menubar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("STKCraft");
            let file = self.language.t("file");
            ui.menu_button(file, |ui| {
                if ui.button(format!("{}\tCtrl+N", self.language.t("new"))).clicked() {
                    self.request_file(PendingFile::New);
                    ui.close();
                }
                if ui.button(format!("{}\tCtrl+O", self.language.t("open"))).clicked() {
                    self.request_file(PendingFile::OpenDialog);
                    ui.close();
                }
                if ui.button(format!("{}\tCtrl+S", self.language.t("save"))).clicked() {
                    self.request_file(PendingFile::Save);
                    ui.close();
                }
                if ui.button(self.language.t("save_as")).clicked() {
                    self.request_file(PendingFile::SaveAsDialog);
                    ui.close();
                }
                ui.separator();
                if ui.button(self.language.t("sample")).clicked() {
                    self.request_file(PendingFile::Sample);
                    ui.close();
                }
                if ui.button(self.language.t("import_sc")).clicked() {
                    self.active_tab = RightTab::Tools;
                    ui.close();
                }
            });
            let edit = self.language.t("edit");
            ui.menu_button(edit, |ui| {
                if ui.button("Undo\tCtrl+Z").clicked() {
                    self.undo();
                    ui.close();
                }
                if ui.button("Redo\tCtrl+Y").clicked() {
                    self.redo();
                    ui.close();
                }
                ui.separator();
                if ui.button(format!("{}\tF2", self.language.t("rename"))).clicked() {
                    if let Some(name) = self.selected.clone() {
                        self.request_object_action(ObjectAction::Rename(name));
                    }
                    ui.close();
                }
                if ui.button(format!("{}\tDel", self.language.t("delete"))).clicked() {
                    if let Some(name) = self.selected.clone() {
                        self.request_object_action(ObjectAction::Delete(name));
                    }
                    ui.close();
                }
                ui.separator();
                if ui.button("Command palette\tCtrl+K").clicked() {
                    self.palette_open = true;
                    ui.close();
                }
            });
            let view = self.language.t("view");
            ui.menu_button(view, |ui| {
                ui.selectable_value(&mut self.view, View::Globe, self.language.t("globe"));
                ui.selectable_value(&mut self.view, View::Map, self.language.t("map"));
                ui.separator();
                for preset in [ViewPreset::Inertial, ViewPreset::EarthFixed, ViewPreset::TopDown] {
                    if ui.button(preset.as_str()).clicked() {
                        self.apply_preset(preset);
                        ui.close();
                    }
                }
                if ui.button(self.language.t("reset_camera")).clicked() {
                    self.camera.reset();
                    ui.close();
                }
                if ui.add_enabled(self.selected.is_some(), egui::Button::new(self.language.t("frame_selected"))).clicked() {
                    self.frame_selected = true;
                    ui.close();
                }
                ui.separator();
                if ui.button(self.language.t("zoom_in")).clicked() {
                    self.camera.zoom_in();
                }
                if ui.button(self.language.t("zoom_out")).clicked() {
                    self.camera.zoom_out();
                }
                ui.separator();
                let mut language = self.language;
                for candidate in Language::ALL {
                    ui.selectable_value(&mut language, candidate, candidate.as_str());
                }
                self.language = language;
                ui.separator();
                ui.label("Theme");
                let mut pref = self.theme_pref;
                for candidate in ThemePref::ALL {
                    if ui.selectable_value(&mut pref, candidate, candidate.as_str()).clicked() {
                        self.theme_pref = candidate;
                        theme::set_theme_pref(candidate);
                        theme::apply(ui.ctx(), candidate);
                    }
                }
            });
            let scenario = self.language.t("scenario");
            ui.menu_button(scenario, |ui| {
                if ui.button(format!("{}\tCtrl+N", self.language.t("create_satellite"))).clicked() {
                    self.request_object_action(ObjectAction::Create(CreateKind::Satellite));
                    ui.close();
                }
                if ui.button(self.language.t("create_facility")).clicked() {
                    self.request_object_action(ObjectAction::Create(CreateKind::Facility));
                    ui.close();
                }
                if ui.button(self.language.t("create_target")).clicked() {
                    self.request_object_action(ObjectAction::Create(CreateKind::Target));
                    ui.close();
                }
                if ui.button(self.language.t("create_sensor")).clicked() {
                    self.request_object_action(ObjectAction::Create(CreateKind::Sensor));
                    ui.close();
                }
                ui.separator();
                if ui.button(self.language.t("scenario_props")).clicked() {
                    self.active_tab = RightTab::Properties;
                    ui.close();
                }
                if ui.button(self.language.t("sample")).clicked() {
                    self.request_file(PendingFile::Sample);
                    ui.close();
                }
            });
            let tools = self.language.t("tools");
            ui.menu_button(tools, |ui| {
                ui.selectable_value(&mut self.active_tab, RightTab::Access, self.language.t("access_tab"));
                ui.selectable_value(&mut self.active_tab, RightTab::Report, self.language.t("report_tab"));
                ui.selectable_value(&mut self.active_tab, RightTab::Tools, self.language.t("tools_tab"));
                ui.separator();
                if ui.button(self.language.t("import_sc")).clicked() {
                    self.active_tab = RightTab::Tools;
                    ui.close();
                }
                if ui.button(self.language.t("kernels")).clicked() {
                    self.active_tab = RightTab::Tools;
                    ui.close();
                }
                if ui.button(self.language.t("ai")).clicked() {
                    self.active_tab = RightTab::Tools;
                    ui.close();
                }
                if ui.button(self.language.t("standards")).clicked() {
                    self.active_tab = RightTab::Tools;
                    ui.close();
                }
                if ui.button(self.language.t("knowledge")).clicked() {
                    self.active_tab = RightTab::Tools;
                    ui.close();
                }
                ui.separator();
                ui.menu_button(self.language.t("units"), |ui| {
                    for unit in [LengthUnit::Km, LengthUnit::Mi, LengthUnit::Nm] {
                        if ui.button(unit.symbol()).clicked() {
                            self.set_unit(unit);
                            ui.close();
                        }
                    }
                });
                ui.menu_button(self.language.t("time"), |ui| {
                    for format in [TimeFormat::Iso, TimeFormat::UtcG, TimeFormat::Jd, TimeFormat::Mjd] {
                        if ui.button(format.as_str()).clicked() {
                            self.set_time_format(format);
                            ui.close();
                        }
                    }
                });
                if ui.button(format!("{}\tCtrl+Shift+P", self.language.t("command_palette"))).clicked() {
                    self.palette_open = true;
                    ui.close();
                }
                if ui.button(self.language.t("export_png")).clicked() {
                    self.pending_export_png = true;
                    ui.close();
                }
            });
            let help = self.language.t("help");
            ui.menu_button(help, |ui| {
                if ui.button(format!("{}\tF1", self.language.t("shortcuts"))).clicked() {
                    self.shortcuts_open = true;
                    ui.close();
                }
                if ui.button(self.language.t("about")).clicked() {
                    self.about_open = true;
                    ui.close();
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.dirty {
                    ui.colored_label(Color32::from_rgb(235, 180, 90), format!("● {}", self.language.t("dirty")));
                }
                let mut language = self.language;
                egui::ComboBox::from_id_salt("menubar-language").selected_text(language.as_str()).show_ui(ui, |ui| {
                    for candidate in Language::ALL {
                        ui.selectable_value(&mut language, candidate, candidate.as_str());
                    }
                });
                self.language = language;
                ui.label(self.language.t("language"));
            });
        });
    }

    #[allow(deprecated)]
    fn draw_forced_file_menu(&mut self, ctx: &egui::Context) {
        let mut action: Option<PendingFile> = None;
        egui::Area::new(egui::Id::new("forced-file-menu")).fixed_pos(egui::pos2(84.0, 28.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(230.0);
                for (label_key, pending) in [
                    ("new", PendingFile::New),
                    ("open", PendingFile::OpenDialog),
                    ("save", PendingFile::Save),
                    ("save_as", PendingFile::SaveAsDialog),
                    ("sample", PendingFile::Sample),
                ] {
                    if ui.button(self.language.t(label_key)).clicked() {
                        action = Some(pending);
                    }
                }
                ui.separator();
                if ui.button(self.language.t("import_sc")).clicked() {
                    self.active_tab = RightTab::Tools;
                }
            });
        });
        if let Some(action) = action {
            self.pending_file = Some(action);
            self.force_file_menu = false;
        }
    }

    fn draw_create_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.create_dialog.clone() else {
            return;
        };
        let title = self.language.t("create_object").to_string();
        let create = self.language.t("create").to_string();
        let cancel = self.language.t("cancel").to_string();
        let mut apply = false;
        let mut close = false;
        let parents: Vec<String> = self
            .engine
            .lock()
            .map(|engine| {
                engine
                    .scenario
                    .as_ref()
                    .map(|scenario| {
                        scenario
                            .facilities
                            .iter()
                            .map(|object| object.name.clone())
                            .chain(scenario.satellites.iter().map(|object| object.name.clone()))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        egui::Window::new(title).collapsible(false).resizable(true).default_width(560.0).default_pos(egui::pos2(330.0, 120.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(self.language.t("name"));
                ui.text_edit_singleline(&mut dialog.name);
            });
            match dialog.kind {
                CreateKind::Satellite => {
                    ui.label(self.language.t("tle1"));
                    ui.text_edit_singleline(&mut dialog.tle1);
                    ui.label(self.language.t("tle2"));
                    ui.text_edit_singleline(&mut dialog.tle2);
                }
                CreateKind::Facility | CreateKind::Target => {
                    ui.horizontal(|ui| {
                        ui.label(self.language.t("latitude"));
                        ui.add(egui::DragValue::new(&mut dialog.lat).speed(0.01));
                        ui.label(self.language.t("longitude"));
                        ui.add(egui::DragValue::new(&mut dialog.lon).speed(0.01));
                    });
                    ui.horizontal(|ui| {
                        ui.label(self.language.t("height"));
                        ui.add(egui::DragValue::new(&mut dialog.height).speed(0.01));
                    });
                }
                CreateKind::Sensor => {
                    ui.horizontal(|ui| {
                        ui.label(self.language.t("parent"));
                        egui::ComboBox::from_id_salt("sensor-parent").selected_text(dialog.parent.clone()).show_ui(ui, |ui| {
                            for parent in &parents {
                                ui.selectable_value(&mut dialog.parent, parent.clone(), parent);
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(self.language.t("half_angle"));
                        ui.add(egui::DragValue::new(&mut dialog.half).speed(0.1));
                        ui.label(self.language.t("azimuth"));
                        ui.add(egui::DragValue::new(&mut dialog.az).speed(0.1));
                        ui.label(self.language.t("elevation"));
                        ui.add(egui::DragValue::new(&mut dialog.el).speed(0.1));
                    });
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(create).clicked() {
                    apply = true;
                }
                if ui.button(cancel).clicked() {
                    close = true;
                }
            });
        });
        self.create_dialog = Some(dialog);
        if close {
            self.create_dialog = None;
        }
        if apply {
            self.apply_create_dialog();
        }
    }

    fn draw_rename_dialog(&mut self, ctx: &egui::Context) {
        let Some(_target) = self.rename_target.clone() else {
            return;
        };
        let title = self.language.t("rename_object").to_string();
        let rename = self.language.t("rename").to_string();
        let cancel = self.language.t("cancel").to_string();
        let mut apply = false;
        let mut close = false;
        egui::Window::new(title).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(self.language.t("name"));
                ui.text_edit_singleline(&mut self.rename_new_name);
            });
            ui.horizontal(|ui| {
                if ui.button(rename).clicked() {
                    apply = true;
                }
                if ui.button(cancel).clicked() {
                    close = true;
                }
            });
        });
        if close {
            self.rename_target = None;
        }
        if apply {
            self.apply_rename();
        }
    }

    fn draw_confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.confirm_discard.clone() else {
            return;
        };
        let title = self.language.t("unsaved").to_string();
        let hint = self.language.t("unsaved_hint").to_string();
        let save = self.language.t("save").to_string();
        let discard = self.language.t("discard").to_string();
        let cancel = self.language.t("cancel").to_string();
        let mut chosen: Option<&str> = None;
        egui::Window::new(title).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(hint);
            ui.horizontal(|ui| {
                if ui.button(save).clicked() {
                    chosen = Some("save");
                }
                if ui.button(discard).clicked() {
                    chosen = Some("discard");
                }
                if ui.button(cancel).clicked() {
                    chosen = Some("cancel");
                }
            });
        });
        match chosen {
            Some("save") => {
                self.save_current();
                if !self.dirty {
                    self.confirm_discard = None;
                    self.run_file_action(action);
                }
            }
            Some("discard") => {
                self.confirm_discard = None;
                self.run_file_action(action);
            }
            Some("cancel") => self.confirm_discard = None,
            Some(_) => {}
            None => {}
        }
    }

    fn draw_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_open {
            return;
        }
        let title = self.language.t("shortcuts").to_string();
        let close = self.language.t("close").to_string();
        let lines = [
            "Ctrl+N  New scenario",
            "Ctrl+O  Open scenario",
            "Ctrl+S  Save scenario",
            "Ctrl+Z / Ctrl+Y  Undo / Redo",
            "Ctrl+K  Command palette",
            "F2  Rename selected",
            "Del  Delete selected",
            "Space  Play / Pause",
            "F1  Shortcuts",
        ];
        let mut open = true;
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            for line in lines {
                ui.label(line);
            }
            ui.separator();
            if ui.button(close).clicked() {
                self.shortcuts_open = false;
            }
        });
        if !open {
            self.shortcuts_open = false;
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        theme::refresh(ui.ctx());
        let style = ui.ctx().style_of(theme::active());
        ui.set_style((*style).clone());
        self.ensure_brand(ui.ctx());
        self.sync_engine_display();
        if self.playing {
            let dt = ui.ctx().input(|input| input.stable_dt) as f64;
            self.advance(dt);
            ui.ctx().request_repaint();
        }
        let wants_keyboard = ui.ctx().egui_wants_keyboard_input();
        let (ctrl, undo_key, redo_key, redo_shift_key, palette_key, save_key, open_key, new_key) = ui.ctx().input(|input| {
            let ctrl = input.modifiers.command || input.modifiers.ctrl;
            (
                ctrl,
                ctrl && !input.modifiers.shift && input.key_pressed(egui::Key::Z),
                ctrl && input.key_pressed(egui::Key::Y),
                ctrl && input.modifiers.shift && input.key_pressed(egui::Key::Z),
                ctrl && input.key_pressed(egui::Key::K),
                ctrl && input.key_pressed(egui::Key::S),
                ctrl && input.key_pressed(egui::Key::O),
                ctrl && input.key_pressed(egui::Key::N),
            )
        });
        if palette_key {
            self.palette_open = !self.palette_open;
        }
        if ui.ctx().input(|input| input.key_pressed(egui::Key::Escape)) {
            self.palette_open = false;
            self.about_open = false;
            self.shortcuts_open = false;
            self.create_dialog = None;
            self.rename_target = None;
        }
        if !wants_keyboard {
            if undo_key {
                self.undo();
            }
            if redo_key || redo_shift_key {
                self.redo();
            }
            if new_key {
                self.request_file(PendingFile::New);
            }
            if open_key {
                self.request_file(PendingFile::OpenDialog);
            }
            if save_key {
                self.request_file(PendingFile::Save);
            }
            if ui.ctx().input(|input| input.key_pressed(egui::Key::F2)) {
                if let Some(name) = self.selected.clone() {
                    self.request_object_action(ObjectAction::Rename(name));
                }
            }
            if ui.ctx().input(|input| input.key_pressed(egui::Key::Delete)) {
                if let Some(name) = self.selected.clone() {
                    self.request_object_action(ObjectAction::Delete(name));
                }
            }
            if ui.ctx().input(|input| input.key_pressed(egui::Key::Space)) {
                self.playing = !self.playing;
            }
            if ui.ctx().input(|input| input.key_pressed(egui::Key::F1)) {
                self.shortcuts_open = true;
            }
        }
        let (range, can_undo, can_redo, has_scenario) = {
            let Ok(engine) = self.engine.lock() else {
                return;
            };
            let range = engine.scenario.as_ref().map(time_range).unwrap_or((0.0, 1.0));
            (range, engine.can_undo(), engine.can_redo(), engine.scenario.is_some())
        };
        let _ = ctrl;

        egui::Panel::top("menubar").frame(egui::Frame::NONE.fill(Tokens::get().chrome).inner_margin(egui::Margin::symmetric(6, 3))).show(ui, |ui| {
            self.draw_menubar(ui);
        });

        egui::Panel::top("toolbar").frame(egui::Frame::NONE.fill(Tokens::get().chrome_dark).inner_margin(egui::Margin::symmetric(6, 3))).show(
            ui,
            |ui| {
                ui.horizontal(|ui| {
                    let (play_icon, play_key) = if self.playing { (icons::Icon::Pause, "pause") } else { (icons::Icon::Play, "play") };
                    if icons::button(ui, play_icon, 18.0, self.language.t(play_key)).clicked() {
                        self.playing = !self.playing;
                    }
                    if ui.button(self.language.t("reset_time")).clicked() {
                        if let Ok(mut engine) = self.engine.lock() {
                            engine.minutes = range.0;
                        }
                    }
                    ui.separator();
                    let add_label = self.language.t("add");
                    ui.menu_button(add_label, |ui| {
                        if ui.button(self.language.t("create_satellite")).clicked() {
                            self.request_object_action(ObjectAction::Create(CreateKind::Satellite));
                            ui.close();
                        }
                        if ui.button(self.language.t("create_facility")).clicked() {
                            self.request_object_action(ObjectAction::Create(CreateKind::Facility));
                            ui.close();
                        }
                        if ui.button(self.language.t("create_target")).clicked() {
                            self.request_object_action(ObjectAction::Create(CreateKind::Target));
                            ui.close();
                        }
                        if ui.button(self.language.t("create_sensor")).clicked() {
                            self.request_object_action(ObjectAction::Create(CreateKind::Sensor));
                            ui.close();
                        }
                    });
                    ui.separator();
                    ui.selectable_value(&mut self.view, View::Globe, self.language.t("globe"));
                    ui.selectable_value(&mut self.view, View::Map, self.language.t("map"));
                    ui.selectable_value(&mut self.view, View::Galaxy, self.language.t("galaxy"));
                    ui.separator();
                    let mut body = self.central_body;
                    let body_text = body_option_text(self.language, self.central_body);
                    egui::ComboBox::from_id_salt("toolbar-body").selected_text(body_text).show_ui(ui, |ui| {
                        ui.label(self.language.t("star"));
                        if let Some(spec) = BodyCatalog::get("sun") {
                            if ui.selectable_label(body == CentralBody::Sun, body_option_text(self.language, CentralBody::Sun)).clicked() {
                                body = CentralBody::Sun;
                            }
                            let _ = spec;
                        }
                        ui.separator();
                        ui.label(self.language.t("planets"));
                        for spec in BodyCatalog::planets() {
                            let Some(candidate) = CentralBody::from_id(spec.id) else { continue };
                            if ui.selectable_label(body == candidate, body_spec_text(self.language, spec)).clicked() {
                                body = candidate;
                            }
                        }
                        ui.separator();
                        ui.label(self.language.t("dwarf_planets"));
                        for spec in BodyCatalog::dwarf_planets() {
                            let Some(candidate) = CentralBody::from_id(spec.id) else { continue };
                            if ui.selectable_label(body == candidate, body_spec_text(self.language, spec)).clicked() {
                                body = candidate;
                            }
                        }
                        ui.separator();
                        ui.label(self.language.t("moons"));
                        for spec in BodyCatalog::satellites() {
                            let Some(candidate) = CentralBody::from_id(spec.id) else { continue };
                            if ui.selectable_label(body == candidate, body_spec_text(self.language, spec)).clicked() {
                                body = candidate;
                            }
                        }
                    });
                    if body != self.central_body {
                        self.select_body(body);
                    }
                    let mut frame = self.display_frame;
                    egui::ComboBox::from_id_salt("toolbar-frame").selected_text(frame.as_str()).show_ui(ui, |ui| {
                        for candidate in DisplayFrame::ALL {
                            ui.selectable_value(&mut frame, candidate, candidate.as_str());
                        }
                    });
                    if frame != self.display_frame {
                        self.display_frame = frame;
                        self.apply_engine_display();
                    }
                    ui.separator();
                    if ui.add_enabled(can_undo, egui::Button::new(self.language.t("undo"))).clicked() {
                        self.undo();
                    }
                    if ui.add_enabled(can_redo, egui::Button::new(self.language.t("redo"))).clicked() {
                        self.redo();
                    }
                    ui.separator();
                    if icons::button(ui, icons::Icon::Settings, 18.0, self.language.t("tools_tab")).clicked() {
                        self.active_tab = RightTab::Tools;
                    }
                    ui.separator();
                    if let Ok(engine) = self.engine.lock() {
                        if let Some(scenario) = &engine.scenario {
                            ui.label(format_clock(scenario, engine_tai(&engine)));
                        }
                        ui.label(format!("{:.1} min", engine.minutes));
                    }
                    ui.separator();
                    if let Some(name) = self.selected.clone() {
                        ui.label(format!("{}: {}", self.language.t("selected_label"), name));
                    }
                });
            },
        );

        if has_scenario {
            egui::Panel::left("tree").frame(egui::Frame::NONE.fill(Tokens::get().panel)).default_size(220.0).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.draw_tree(ui);
                });
            });
            egui::Panel::right("right").frame(egui::Frame::NONE.fill(Tokens::get().panel)).default_size(360.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for tab in RightTab::ALL {
                        ui.selectable_value(&mut self.active_tab, tab, self.language.t(tab.as_key()));
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| match self.active_tab {
                    RightTab::Properties => {
                        self.draw_properties(ui);
                        ui.separator();
                        self.draw_legend(ui);
                    }
                    RightTab::Access => self.draw_access(ui),
                    RightTab::Report => self.draw_report(ui),
                    RightTab::Tools => {
                        self.draw_import(ui);
                        ui.separator();
                        self.draw_kernels(ui);
                        ui.separator();
                        self.draw_ai(ui);
                        ui.separator();
                        self.draw_standards(ui);
                        ui.separator();
                        self.draw_knowledge(ui);
                    }
                });
            });
        }

        egui::Panel::bottom("time-status").frame(egui::Frame::NONE.fill(Tokens::get().chrome_dark).inner_margin(egui::Margin::symmetric(6, 3))).show(
            ui,
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(self.language.t("time"));
                    let visuals = ui.visuals_mut();
                    visuals.widgets.inactive.bg_fill = Color32::from_rgb(38, 58, 78);
                    visuals.widgets.hovered.bg_fill = Color32::from_rgb(58, 88, 118);
                    visuals.selection.bg_fill = Color32::from_rgb(78, 138, 198);
                    let mut minutes = self.engine.lock().map(|engine| engine.minutes).unwrap_or(range.0);
                    let slider_width = (ui.available_width() - 180.0).max(120.0);
                    if ui.add_sized([slider_width, 18.0], egui::Slider::new(&mut minutes, range.0..=range.1).show_value(false)).changed() {
                        if let Ok(mut engine) = self.engine.lock() {
                            engine.minutes = minutes;
                        }
                    }
                    ui.label(if self.dirty { format!("● {}", self.language.t("dirty")) } else { String::new() });
                });
                ui.horizontal(|ui| {
                    let status = if self.status.is_empty() { self.language.t("status").to_string() } else { self.status.clone() };
                    ui.colored_label(Color32::from_rgb(150, 180, 200), status);
                    ui.separator();
                    if let Ok(engine) = self.engine.lock() {
                        if let Some(scenario) = &engine.scenario {
                            ui.label(format!(
                                "{}: {}",
                                self.language.t("objects"),
                                scenario.satellites.len() + scenario.facilities.len() + scenario.targets.len() + scenario.sensors.len()
                            ));
                            ui.separator();
                        }
                    }
                    if let Some(selected) = &self.selected {
                        ui.label(format!("{}: {selected}", self.language.t("selected_label")));
                        ui.separator();
                    }
                    ui.label(self.language.t("command_hint"));
                    ui.separator();
                    if ui.button(self.language.t("shortcuts")).clicked() {
                        self.shortcuts_open = true;
                    }
                    ui.separator();
                    ui.label(format!("v{}", env!("CARGO_PKG_VERSION")));
                });
            },
        );

        egui::CentralPanel::default().show(ui, |ui| {
            if has_scenario {
                self.draw_canvas(ui);
            } else {
                self.draw_welcome(ui);
            }
        });

        let ctx = ui.ctx().clone();
        if self.palette_open {
            self.draw_palette(&ctx);
        }
        if self.about_open {
            self.draw_about(&ctx);
        }
        self.draw_create_dialog(&ctx);
        self.draw_rename_dialog(&ctx);
        self.draw_confirm_dialog(&ctx);
        self.draw_shortcuts(&ctx);
        if self.force_file_menu {
            self.draw_forced_file_menu(&ctx);
        }

        if let Some(body) = self.pending_body.take() {
            self.select_body(body);
        }
        if let Some(action) = self.pending_object.take() {
            self.apply_object_action(action);
        }
        if let Some(action) = self.pending_file.take() {
            let needs_confirm =
                self.dirty && matches!(action, PendingFile::New | PendingFile::OpenDialog | PendingFile::Open(_) | PendingFile::Sample);
            if needs_confirm {
                self.confirm_discard = Some(action);
            } else {
                self.run_file_action(action);
            }
        }
        if self.pending_export_png {
            self.pending_export_png = false;
            self.export_png_to("dist/ui-export.png", 1280, 800);
        }
        if self.pending_access_compute {
            self.pending_access_compute = false;
            if let (Some(from), Some(to)) = (self.access_from.clone(), self.access_to.clone()) {
                self.compute_access(&from, &to, range.0, range.1);
            }
        }
        if let Some(edit) = self.pending_edit.take() {
            self.apply_edit(edit);
        }
        if let Some((name, propagator)) = self.pending_propagator.take() {
            self.set_propagator(&name, propagator);
        }

        self.ui_screenshot_frames = self.ui_screenshot_frames.saturating_add(1);
        if !self.ui_screenshot_requested && self.ui_screenshot_frames >= 3 {
            if let Some(path) = self.ui_screenshot.clone() {
                self.ui_screenshot_requested = true;
                let ctx_for_close = ctx.clone();
                let target_size = self.ui_screenshot_size;
                ctx.request_screenshot(move |image| {
                    let width = image.size[0];
                    let height = image.size[1];
                    let mut rgba = Vec::with_capacity(width.saturating_mul(height).saturating_mul(4));
                    for pixel in &image.pixels {
                        rgba.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b(), pixel.a()]);
                    }
                    if let Some(buffer) = image::RgbaImage::from_raw(width as u32, height as u32, rgba) {
                        let saved = if let Some((target_width, target_height)) = target_size {
                            if target_width > 0 && target_height > 0 && (target_width, target_height) != (buffer.width(), buffer.height()) {
                                image::imageops::resize(&buffer, target_width, target_height, image::imageops::FilterType::Triangle)
                            } else {
                                buffer.clone()
                            }
                        } else {
                            buffer.clone()
                        };
                        let _ = saved.save(&path);
                    }
                    ctx_for_close.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            }
        }
    }
}
impl eframe::App for StkApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn engine_with_objects() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Default::default()).unwrap();
        if let Some(scenario) = engine.scenario.as_mut() {
            scenario.add_facility("STATION", 28.5, -80.6, 0.02, None).unwrap();
            scenario.add_target("TARGET-1", 35.0, -120.0, 0.0, None).unwrap();
            scenario.add_sensor("STATION-SENSOR", "STATION", 30.0, 45.0, 10.0, None).unwrap();
        }
        engine
    }

    #[test]
    fn time_range_is_seven_days_for_sample() {
        let s = Scenario::sample();
        let (start, stop) = time_range(&s);
        assert!((start - 0.0).abs() < f64::EPSILON);
        assert!((stop - 10_080.0).abs() < 1.0);
    }

    #[test]
    fn advance_wraps_within_range() {
        let range = (0.0, 100.0);
        assert!((advance_minutes(0.0, 60.0, 1.0, range) - 1.0).abs() < 1e-9);
        assert!((advance_minutes(99.0, 120.0, 1.0, range) - 1.0).abs() < 1e-9);
        assert_eq!(advance_minutes(f64::NAN, 60.0, 1.0, range), 0.0);
    }

    #[test]
    fn camera_drag_updates_orientation() {
        let mut camera = Camera::default();
        let before = camera.yaw;
        camera.drag(10.0, 0.0);
        assert!((camera.yaw - before).abs() > 0.0);
    }

    #[test]
    fn object_tree_groups_and_nests_sensors() {
        let engine = engine_with_objects();
        let scenario = engine.scenario.as_ref().unwrap();
        let rows = object_tree(scenario);
        let satellites: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Satellite).collect();
        let facilities: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Facility).collect();
        let targets: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Target).collect();
        let sensors: Vec<&TreeRow> = rows.iter().filter(|row| row.kind == ObjectKind::Sensor).collect();
        assert_eq!(satellites.len(), 2);
        assert!(satellites.iter().all(|row| row.propagator == Some(Propagator::Sgp4)));
        assert_eq!(facilities.len(), 1);
        assert_eq!(targets.len(), 1);
        assert_eq!(sensors.len(), 1);
        assert_eq!(sensors[0].depth, 1);
        let facility_index = rows.iter().position(|row| row.name == "STATION").unwrap();
        assert_eq!(rows[facility_index + 1].name, "STATION-SENSOR");
    }

    #[test]
    fn display_unit_and_time_format_are_used() {
        let engine = engine_with_objects();
        let mut scenario = engine.scenario.as_ref().unwrap().clone();
        scenario.display.length_unit = LengthUnit::Mi;
        assert!(format_length(&scenario, 100.0).contains("mi"));
        scenario.display.length_unit = LengthUnit::Km;
        assert!(format_length(&scenario, 100.0).contains("km"));
        scenario.display.time_format = TimeFormat::Jd;
        let jd = format_clock(&scenario, scenario.epoch);
        scenario.display.time_format = TimeFormat::Iso;
        let iso = format_clock(&scenario, scenario.epoch);
        assert!(jd.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-'));
        assert!(iso.contains('T') && iso.ends_with('Z'));
    }

    #[test]
    fn save_and_load_round_trip() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let dir = std::env::temp_dir().join("stkcraft-ui-save-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scenario.stkcraft");
        let mut app = StkApp::new(shared);
        app.save_to_path(&path);
        assert!(path.exists(), "{}", app.status);
        app.open_path(&path);
        assert!(app.status.contains(&app.language.t("open").to_string()), "{}", app.status);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn selectors_update_engine_state() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.display_frame = DisplayFrame::Itrf;
        app.central_body = CentralBody::Sun;
        app.access_from = Some("STATION".to_string());
        app.access_to = Some("ISS (ZARYA)".to_string());
        app.access_windows = vec![(0.0, 10_000.0)];
        app.language = Language::ZhHans;
        app.palette_open = true;
        app.about_open = true;
        app.apply_engine_display();
        assert!(app.status.starts_with("Body "), "{}", app.status);
        app.sync_engine_display();
        assert_eq!(app.engine_display_frame.as_deref(), Some("itrf"));
        assert_eq!(app.engine_central_body.as_deref(), Some("sun"));
        assert!(app.eop_summary.starts_with("EOP:"));
    }

    #[test]
    fn display_state_parses_and_defaults() {
        let engine = engine_with_objects();
        let mut app = StkApp::new(Arc::new(Mutex::new(engine)));
        assert_eq!(app.display_frame, DisplayFrame::Icrf);
        assert_eq!(app.central_body, CentralBody::Earth);
        assert!(app.eop_summary.starts_with("EOP:"));
        app.display_frame = DisplayFrame::Teme;
        app.central_body = CentralBody::Moon;
        assert_eq!(parse_display_frame("itrf"), Some(DisplayFrame::Itrf));
        assert_eq!(parse_display_frame("teme"), Some(DisplayFrame::Teme));
        assert_eq!(parse_display_frame("fixed"), Some(DisplayFrame::Itrf));
        assert_eq!(parse_central_body("sun"), Some(CentralBody::Sun));
        assert_eq!(parse_central_body("earth"), Some(CentralBody::Earth));
        assert_eq!(parse_central_body("mars"), None);
    }

    #[test]
    fn propagator_selection_updates_engine() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.set_propagator("ISS (ZARYA)", Propagator::Hpop);
        assert!(app.status.contains("hpop"), "{}", app.status);
        let engine = shared.lock().unwrap();
        let satellite = engine.scenario.as_ref().unwrap().satellite("ISS (ZARYA)").unwrap();
        assert_eq!(satellite.propagator, Propagator::Hpop);
        assert!(satellite.hpop.is_some());
    }

    #[test]
    fn sensor_edit_updates_engine() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.apply_edit(PendingEdit::Sensor {
            name: "STATION-SENSOR".to_string(),
            rect: true,
            half: 30.0,
            half_w: 12.0,
            half_h: 6.0,
            tracking: true,
            target: "TARGET-1".to_string(),
            az: 0.0,
            el: 0.0,
        });
        assert!(app.status.contains("sensor.set"), "{}", app.status);
        let engine = shared.lock().unwrap();
        let scenario = engine.scenario.as_ref().unwrap();
        let sensor = scenario.sensors.iter().find(|sensor| sensor.name == "STATION-SENSOR").unwrap();
        match sensor.fov {
            SensorFov::Rectangular { half_width_deg, half_height_deg } => {
                assert!((half_width_deg - 12.0).abs() < 1e-9);
                assert!((half_height_deg - 6.0).abs() < 1e-9);
            }
            _ => panic!("expected rectangular fov"),
        }
        assert!(matches!(&sensor.boresight, Boresight::Tracking { target } if target == "TARGET-1"));
    }

    #[test]
    fn facility_edit_updates_engine() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.apply_edit(PendingEdit::Facility { name: "STATION".to_string(), lat: 10.5, lon: 20.5, height: 0.5, mask: 5.0 });
        assert!(app.status.contains("facility.set"), "{}", app.status);
        let engine = shared.lock().unwrap();
        let facility = engine.scenario.as_ref().unwrap().facilities.iter().find(|facility| facility.name == "STATION").unwrap();
        assert!((facility.lat_deg - 10.5).abs() < 1e-12);
        assert!((facility.elevation_mask_deg - 5.0).abs() < 1e-12);
    }

    #[test]
    fn access_panel_computes_windows() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.access_from = Some("STATION".to_string());
        app.access_to = Some("ISS (ZARYA)".to_string());
        app.access_min_elevation_on = true;
        app.access_min_elevation = 0.0;
        app.compute_access("STATION", "ISS (ZARYA)", 0.0, 2880.0);
        assert!(app.access_status.starts_with("Access:"), "{}", app.access_status);
        assert!(app.access_overlay().is_some());
    }

    #[test]
    fn view_presets_zoom_and_png_export() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.apply_preset(ViewPreset::EarthFixed);
        assert_eq!(app.display_frame, DisplayFrame::Itrf);
        assert!(app.status.contains("Earth-fixed"), "{}", app.status);
        app.camera.zoom_by(0.5);
        assert!(app.camera.zoom > 1.0);
        app.camera.pan_by(10.0, -5.0);
        assert!((app.camera.pan_x - 10.0).abs() < 1e-6);
        app.apply_preset(ViewPreset::TopDown);
        assert!(app.camera.pitch > 1.0);
        let path = std::env::temp_dir().join("stkcraft_m6_export_test.png");
        let text = path.to_string_lossy().to_string();
        app.export_png_to(&text, 320, 200);
        assert!(app.status.contains("Exported"), "{}", app.status);
        assert!(path.exists());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn report_panel_generates_previews_exports_and_reports_errors() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.report_kind = "orbit".to_string();
        app.report_target = "ISS (ZARYA)".to_string();
        app.report_format = "txt".to_string();
        app.generate_report();
        assert!(app.report_status.starts_with("Report:"), "{}", app.report_status);
        assert!(!app.report_content.is_empty());
        assert!(app.report_content.contains("ISS"));
        app.report_format = "csv".to_string();
        app.generate_report();
        assert!(app.report_content.contains(','), "{}", app.report_content);
        app.report_target = "MISSING".to_string();
        app.generate_report();
        assert!(app.report_status.starts_with("Report failed:"), "{}", app.report_status);
        app.report_target = "ISS (ZARYA)".to_string();
        let report_path = std::env::temp_dir().join("stkcraft_m7_report.txt");
        app.report_save_path = report_path.to_string_lossy().to_string();
        app.save_report();
        assert!(app.report_status.starts_with("Report saved:"), "{}", app.report_status);
        assert!(report_path.exists());
        let chart_path = std::env::temp_dir().join("stkcraft_m7_report.svg");
        app.report_chart_format = "svg".to_string();
        app.export_chart_to(&chart_path.to_string_lossy(), 320, 200);
        assert!(app.report_status.starts_with("Chart exported:"), "{}", app.report_status);
        assert!(chart_path.exists());
        let _ = std::fs::remove_file(&report_path);
        let _ = std::fs::remove_file(&chart_path);
    }

    #[test]
    fn stk_import_scan_import_and_error_report() {
        let stamp = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("stkcraft-ui-sc-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Demo.sc"),
            "stk.v.12.0\nBEGIN Scenario\n Name \"Imported Demo\"\n BeginTime \"1 Jan 2026 00:00:00.000\"\n EndTime \"1 Jan 2026 01:00:00.000\"\nEND Scenario\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("Sat1.sat"),
            "stk.v.12.0\nBEGIN Satellite\n Name \"Sat1\"\n Propagator \"SGP4\"\n TLE1 \"1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999\"\n TLE2 \"2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345\"\nEND Satellite\n",
        )
        .unwrap();
        std::fs::write(dir.join("Gs.fac"), "stk.v.12.0\nBEGIN Facility\n Name \"Gs\"\n Latitude 10.0\n Longitude 20.0\n Height 0.2\nEND Facility\n")
            .unwrap();
        std::fs::write(dir.join("Workbook.wb"), "recorded only\n").unwrap();

        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.stk_import_path = dir.to_string_lossy().to_string();
        app.scan_stk_import(false);
        assert!(app.stk_import_status.starts_with("STK import:"), "{}", app.stk_import_status);
        assert!(app.stk_import_report.contains("Imported Demo"));
        assert!(app.stk_import_report.contains("fidelity: A"));
        assert!(app.stk_import_report.contains("Sat1"));
        assert!(app.stk_import_report.contains("workbook"));
        app.scan_stk_import(true);
        assert!(app.stk_import_status.contains("imported"), "{}", app.stk_import_status);
        {
            let engine = shared.lock().unwrap();
            assert_eq!(engine.scenario.as_ref().unwrap().name, "Imported Demo");
        }
        app.stk_import_path = dir.join("missing").to_string_lossy().to_string();
        app.scan_stk_import(false);
        assert!(app.stk_import_status.contains("failed"), "{}", app.stk_import_status);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn kernel_panel_lists_and_reports_errors() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.refresh_kernels();
        assert_eq!(app.kernel_list_text, "No kernels loaded");
        assert!(app.kernel_status.contains('0'), "{}", app.kernel_status);
        app.kernel_path = std::env::temp_dir().join("stkcraft_missing_kernel.bsp").to_string_lossy().to_string();
        app.load_kernel();
        assert!(app.kernel_status.contains("failed"), "{}", app.kernel_status);
        app.query_kernel();
        assert!(app.kernel_status.contains("failed"), "{}", app.kernel_status);
        assert!(app.kernel_state_text.is_empty());
    }

    #[test]
    fn language_table_switches_between_english_and_chinese() {
        assert_eq!(Language::En.t("play"), "Play");
        assert_eq!(Language::ZhHans.t("play"), "播放");
        assert_eq!(Language::En.t("about"), "About");
        assert_eq!(Language::ZhHans.t("about"), "关于");
        assert_eq!(Language::ZhHans.t("clock"), "时钟");
        assert_eq!(Language::ZhHans.t("canvas_hint"), "拖拽旋转 · 右键平移 · 滚轮缩放");
        assert_eq!(Language::ZhHans.t("satellites"), "卫星");
        assert_eq!(Language::En.t("unknown_key"), "unknown_key");
        assert_ne!(Language::En.as_str(), Language::ZhHans.as_str());
    }

    #[test]
    fn command_palette_filters_and_executes() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.palette_query = "sample".to_string();
        let commands = app.filtered_commands();
        assert!(commands.iter().any(|(id, label, _)| id == "scenario.sample" && label == "Load Sample"));
        app.run_command("scenario.sample");
        assert!(app.status.contains("Load Sample"), "{}", app.status);
        assert!(shared.lock().unwrap().scenario.is_some());
        app.palette_query = "definitely-no-such-command".to_string();
        assert!(app.filtered_commands().is_empty());
        app.run_command("not.a.command");
        assert!(app.status.contains("failed"), "{}", app.status);
    }

    #[test]
    fn about_lines_include_version_build_and_command_count() {
        let engine = engine_with_objects();
        let app = StkApp::new(Arc::new(Mutex::new(engine)));
        let lines = app.about_lines();
        assert!(lines.first().is_some_and(|line| line.starts_with("STKCraft ")));
        assert!(lines.iter().any(|line| line.starts_with("Commit:")));
        assert!(lines.iter().any(|line| line.starts_with("Build date:")));
        assert!(lines.iter().any(|line| line.starts_with("Commands:")));
    }

    #[test]
    fn ai_panel_requires_consent_and_can_use_mock_provider() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.refresh_ai_status();
        assert!(app.ai_status.contains("enabled=false"), "{}", app.ai_status);
        app.ai_question = "What is in the standards library?".to_string();
        app.ai_consent = false;
        app.ask_ai();
        assert!(app.ai_status.contains("consent"), "{}", app.ai_status);
        app.ai_consent = true;
        app.ask_ai();
        assert!(app.ai_status.contains("failed"), "{}", app.ai_status);
        app.enable_ai();
        app.ask_ai();
        assert!(app.ai_status.contains("mock answer"), "{}", app.ai_status);
        assert!(!app.ai_answer.is_empty());
    }

    #[test]
    fn standards_panel_mounts_searches_and_gets_documents() {
        let stamp = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("stkcraft-ui-standards-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), "orbit determination and access analysis notes").unwrap();
        std::fs::write(
            dir.join("readme.md"),
            "# Orbit
Orbit determination reference text",
        )
        .unwrap();

        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.search_standards();
        assert!(app.standards_status.contains("failed"), "{}", app.standards_status);
        app.standards_path = dir.to_string_lossy().to_string();
        app.mount_standards();
        assert!(app.standards_status.contains("mounted"), "{}", app.standards_status);
        app.standards_query = "orbit".to_string();
        app.search_standards();
        assert!(!app.standards_hits.is_empty(), "{}", app.standards_status);
        app.get_standard();
        assert!(app.standards_result.contains("Citation:"), "{}", app.standards_result);
        assert!(app.standards_result.contains("Excerpt:"), "{}", app.standards_result);
        app.standards_path = dir.join("missing").to_string_lossy().to_string();
        app.mount_standards();
        assert!(app.standards_status.contains("failed"), "{}", app.standards_status);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn knowledge_panel_status_search_and_skill_detail() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.refresh_knowledge();
        assert!(app.knowledge_status.contains("Knowledge:"), "{}", app.knowledge_status);
        assert!(app.knowledge_status.contains("commands"), "{}", app.knowledge_status);
        app.knowledge_query = "satellite".to_string();
        app.search_knowledge();
        assert!(app.knowledge_status.contains("hit"), "{}", app.knowledge_status);
        assert!(!app.knowledge_hits.is_empty(), "{}", app.knowledge_status);
        assert!(!app.knowledge_detail.is_empty(), "expected auto-loaded skill detail");
        assert!(app.knowledge_detail.contains("Commands:"), "{}", app.knowledge_detail);
        assert!(app.knowledge_detail.contains("Properties:"), "{}", app.knowledge_detail);
        assert!(app.knowledge_detail.contains("Constraints:"), "{}", app.knowledge_detail);
        assert!(app.knowledge_detail.contains("Formulas:"), "{}", app.knowledge_detail);
        app.load_knowledge_skill("NOPE");
        assert!(app.knowledge_status.contains("failed"), "{}", app.knowledge_status);
    }

    #[test]
    fn welcome_state_loads_sample_and_requests_new() {
        let shared = Arc::new(Mutex::new(Engine::new()));
        let mut app = StkApp::new(Arc::clone(&shared));
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        assert!(shared.lock().unwrap().scenario.is_none());
        app.pending_file = Some(PendingFile::Sample);
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        assert!(shared.lock().unwrap().scenario.is_some());
        assert_eq!(app.selected.as_deref(), Some("ISS (ZARYA)"));
    }

    #[test]
    fn object_create_rename_delete_actions_update_engine() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.create_dialog = Some(CreateDialog {
            kind: CreateKind::Facility,
            name: "NEWFAC".to_string(),
            lat: 1.0,
            lon: 2.0,
            height: 0.1,
            tle1: String::new(),
            tle2: String::new(),
            parent: String::new(),
            half: 30.0,
            az: 0.0,
            el: 0.0,
        });
        app.apply_create_dialog();
        assert!(app.dirty, "{}", app.status);
        assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC").is_some());
        app.apply_object_action(ObjectAction::Rename("NEWFAC".to_string()));
        app.rename_new_name = "NEWFAC2".to_string();
        app.apply_rename();
        assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC2").is_some());
        app.apply_object_action(ObjectAction::Delete("NEWFAC2".to_string()));
        assert!(shared.lock().unwrap().scenario.as_ref().unwrap().object("NEWFAC2").is_none());
    }

    #[test]
    fn dirty_file_action_opens_discard_confirmation() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.dirty = true;
        app.pending_file = Some(PendingFile::New);
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        assert!(app.confirm_discard.is_some());
    }

    #[test]
    fn scene_image_textures_are_limited_to_256px() {
        let large = SceneImage {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
            image_width: 512,
            image_height: 320,
            rgba: vec![200; 512 * 320 * 4],
            background: false,
        };
        let color = scene_image_texture(&large);
        assert!(color.size[0] <= 256 && color.size[1] <= 256, "texture must be limited to 256px");
        let key_a = scene_image_key(&large);
        let mut other = large.clone();
        other.background = true;
        assert_ne!(key_a, scene_image_key(&other));
        assert!(scene_image_texture(&SceneImage { image_width: 0, image_height: 0, rgba: Vec::new(), ..large }).size[0] == 0);
    }

    #[test]
    fn all_32_central_bodies_select_without_engine_body_set() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        for body in CentralBody::ALL {
            app.select_body(body);
            assert_eq!(app.central_body, body);
        }
        app.select_body(CentralBody::Jupiter);
        assert!(app.status.contains("Display-only"), "{}", app.status);
        let engine = shared.lock().unwrap();
        assert!(matches!(
            engine.scenario.as_ref().unwrap().central_body,
            stkcraft_scenario::CentralBody::Earth | stkcraft_scenario::CentralBody::Moon | stkcraft_scenario::CentralBody::Sun
        ));
        assert_ne!(engine.scenario.as_ref().unwrap().central_body.as_str(), "jupiter");
    }

    #[test]
    fn galaxy_view_switches_and_renders_milky_way() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(Arc::clone(&shared));
        app.view = View::Galaxy;
        let scenario = shared.lock().unwrap().scenario.clone().unwrap();
        let scene = build_milky_way_view(&scenario, 0.0, 800, 600);
        assert!(!scene.images.is_empty());
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        assert_eq!(app.view, View::Galaxy);
    }

    #[test]
    fn shell_draws_both_views_with_grouped_tree() {
        let engine = engine_with_objects();
        let shared = Arc::new(Mutex::new(engine));
        let mut app = StkApp::new(shared);
        app.selected = Some("STATION".to_string());
        app.display_frame = DisplayFrame::Itrf;
        app.central_body = CentralBody::Sun;
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(900.0, 650.0))), ..Default::default() };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
        app.view = View::Map;
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.show(ui));
        });
        output.textures_delta.clear();
    }
}
