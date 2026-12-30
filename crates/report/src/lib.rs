//! Reports and charts: text/CSV tables, orbit and access charts as SVG and PNG. Pure Rust,
//! bounded output, no panics on hostile input. Typed orbit and AER charts use shared native marks.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use stkcraft_access::AccessWindow;
use stkcraft_frames::Frame;
use stkcraft_scenario::{BodyId, ObjectRef, Scenario, ScenarioError, StateResolver, resolve_for_body};
use thiserror::Error;

pub mod access;
pub mod aer;
pub mod chain;
pub mod intervals;
pub mod lighting;
pub mod orbit;
mod plot;

pub const MAX_REPORT_ROWS: usize = 10_000;
pub const MAX_CHART_PIXELS: u32 = 4_096;

#[derive(Debug, Error)]
pub enum ReportError {
    #[error("unknown report target {0}")]
    UnknownTarget(String),
    #[error("object {0} has no state")]
    NoState(String),
    #[error("object {target} has no state: {source}")]
    State { target: String, source: ScenarioError },
    #[error("report has no rows")]
    Empty,
    #[error("invalid report request: {0}")]
    InvalidRequest(&'static str),
    #[error("report exceeds the row limit")]
    TooManyRows,
    #[error("invalid chart size: {0}")]
    InvalidChart(&'static str),
    #[error("chart rendering failed: {0}")]
    Render(String),
    /// The target's state is unavailable at a report bound, found before any interior sample.
    #[error("report dependency unavailable at the {bound} bound ({minutes} min): {source}")]
    Dependency { bound: &'static str, minutes: f64, source: Box<ReportError> },
    /// The target's state became unavailable inside the range after both bounds passed; no partial
    /// report is returned.
    #[error("report dependency unavailable inside the interval at {minutes} min: {source}")]
    InteriorDependency { minutes: f64, source: Box<ReportError> },
}

/// Error class for traces; target names and error texts are user data and are never traced.
fn error_class(error: &ReportError) -> &'static str {
    match error {
        ReportError::UnknownTarget(_) => "unknown_target",
        ReportError::NoState(_) => "no_state",
        ReportError::State { .. } => "state",
        ReportError::Empty => "empty",
        ReportError::InvalidRequest(_) => "invalid_request",
        ReportError::TooManyRows => "too_many_rows",
        ReportError::InvalidChart(_) => "invalid_chart",
        ReportError::Render(_) => "render",
        ReportError::Dependency { .. } | ReportError::InteriorDependency { .. } => "dependency",
    }
}

/// Minutes at which a dependency failed, for traces.
fn failed_minutes(error: &ReportError) -> Option<f64> {
    match error {
        ReportError::Dependency { minutes, .. } | ReportError::InteriorDependency { minutes, .. } => Some(*minutes),
        _ => None,
    }
}

fn report_kind_class(kind: ReportKind) -> &'static str {
    match kind {
        ReportKind::Orbit => "orbit",
        ReportKind::Access => "access",
        ReportKind::Object => "object",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportKind {
    Orbit,
    Access,
    Object,
}

#[derive(Clone, Debug)]
pub struct ReportRequest {
    pub kind: ReportKind,
    pub target: String,
    pub from_minutes: f64,
    pub to_minutes: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// Test shorthand only. Production callers pass the engine's mission-state resolver to
/// [`generate_with_resolver`], so reports never see a second state source.
#[cfg(test)]
fn generate(scenario: &Scenario, windows: &[AccessWindow], request: &ReportRequest) -> Result<Report, ReportError> {
    generate_with_resolver(scenario, windows, request, &|name, frame, minutes| scenario.object_state(name, frame, minutes))
}

/// Generate a report through the caller's state resolver (the engine's mission snapshot). An orbit
/// report checks its target at both range bounds before any interior sample
/// (`ReportError::Dependency` names the bound) and names the minute of a failure inside the range
/// (`ReportError::InteriorDependency`); no partial report is returned. DEBUG contract
/// `report::generate_with_resolver`: report kind, range (minutes from the scenario epoch, TAI) and
/// window count in; the row count, or the error class and `failed_at_minutes`, out. Target names
/// and error texts are never traced.
pub fn generate_with_resolver(
    scenario: &Scenario,
    windows: &[AccessWindow],
    request: &ReportRequest,
    resolver: &StateResolver<'_>,
) -> Result<Report, ReportError> {
    let result = generate_with_resolver_untraced(scenario, windows, request, resolver);
    stkcraft_trace::function_result("report::generate_with_resolver", || {
        let input = stkcraft_trace::json!({"kind": report_kind_class(request.kind), "from_minutes": request.from_minutes,
            "to_minutes": request.to_minutes, "time_scale": "TAI", "windows": windows.len()});
        match &result {
            Ok(report) => stkcraft_trace::json!({"input": input, "output": {"rows": report.rows.len()}}),
            Err(error) => stkcraft_trace::json!({"input": input, "error": error_class(error), "failed_at_minutes": failed_minutes(error)}),
        }
    });
    result
}

fn generate_with_resolver_untraced(
    scenario: &Scenario,
    windows: &[AccessWindow],
    request: &ReportRequest,
    resolver: &StateResolver<'_>,
) -> Result<Report, ReportError> {
    match request.kind {
        ReportKind::Orbit => orbit_report(scenario, request, resolver),
        ReportKind::Access => Ok(access::access_report(scenario, request, windows)?.report()),
        ReportKind::Object => object_report(scenario),
    }
}

/// Default number of intervals when an orbit report omits its cadence.
pub const ORBIT_REPORT_SAMPLES: usize = 10;

/// Default ten equal intervals in TAI minutes from epoch. Consumers of a generated
/// table should use its exact sample times, including any explicit cadence.
/// DEBUG contract `report::orbit_sample_minutes`: range and sample count in; times or error out.
pub fn orbit_sample_minutes(request: &ReportRequest) -> Result<Vec<f64>, ReportError> {
    let result = (|| {
        if !request.from_minutes.is_finite() || !request.to_minutes.is_finite() || request.to_minutes <= request.from_minutes {
            return Err(ReportError::InvalidRequest("time range must be finite and increasing"));
        }
        let span = request.to_minutes - request.from_minutes;
        let times: Vec<f64> = (0..=ORBIT_REPORT_SAMPLES)
            .map(|index| {
                if index == ORBIT_REPORT_SAMPLES {
                    request.to_minutes
                } else {
                    request.from_minutes + span * index as f64 / ORBIT_REPORT_SAMPLES as f64
                }
            })
            .collect();
        if times.iter().any(|time| !time.is_finite()) {
            return Err(ReportError::InvalidRequest("time range must be finite and increasing"));
        }
        Ok(times)
    })();
    stkcraft_trace::function_result("report::orbit_sample_minutes", || {
        stkcraft_trace::json!({
            "input": {"from_minutes": request.from_minutes, "to_minutes": request.to_minutes, "samples": ORBIT_REPORT_SAMPLES, "time_scale": "TAI"},
            "output": {"minutes": result.as_ref().ok()},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

fn orbit_report(scenario: &Scenario, request: &ReportRequest, resolver: &StateResolver<'_>) -> Result<Report, ReportError> {
    let result = orbit::sample(scenario, request, None, resolver).map(|table| table.report(&request.target));
    stkcraft_trace::function_result("report::orbit_report", || {
        let input = stkcraft_trace::json!({"from_minutes": request.from_minutes, "to_minutes": request.to_minutes,
            "time_scale": "TAI", "frame": "ICRF", "origin": "geocentric", "object_id": scenario.object(&request.target).map(ObjectRef::id),
            "expected_body_naif_id":scenario.object(&request.target).and_then(|o|match o{ObjectRef::Satellite(s)=>Some(s.body.naif_id()),ObjectRef::Facility(f)=>Some(f.body.naif_id()),ObjectRef::Target(t)=>Some(t.body.naif_id()),ObjectRef::Sensor(_)|ObjectRef::Constellation(_) | ObjectRef::Chain(_)=>None}),"units":["km","km/s"]});
        match &result {
            Ok(report) => stkcraft_trace::json!({"input": input, "output": {"rows": report.rows.len()}}),
            Err(error) => stkcraft_trace::json!({"input": input, "error": error_class(error), "failed_at_minutes": failed_minutes(error)}),
        }
    });
    result
}

fn object_report(scenario: &Scenario) -> Result<Report, ReportError> {
    let objects = scenario.objects();
    if objects.len() > MAX_REPORT_ROWS {
        return Err(ReportError::TooManyRows);
    }
    let mut report = Report {
        title: "Object inventory".to_string(),
        columns: vec!["name".to_string(), "kind".to_string(), "parent".to_string()],
        rows: Vec::new(),
    };
    for object in objects {
        report.rows.push(vec![object.name().to_string(), format!("{:?}", object.kind()), object.parent().unwrap_or("-").to_string()]);
    }
    if report.rows.is_empty() {
        return Err(ReportError::Empty);
    }
    Ok(report)
}

fn csv_escape(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn txt_escape(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

pub fn to_txt(report: &Report) -> String {
    let mut out = format!("{}\n\n", txt_escape(&report.title));
    let columns: Vec<String> = report.columns.iter().map(|column| txt_escape(column)).collect();
    out.push_str(&columns.join("\t"));
    out.push('\n');
    for row in &report.rows {
        let cells: Vec<String> = row.iter().map(|cell| txt_escape(cell)).collect();
        out.push_str(&cells.join("\t"));
        out.push('\n');
    }
    out
}

pub fn to_csv(report: &Report) -> String {
    let mut out = String::new();
    out.push_str(&report.columns.iter().map(|column| csv_escape(column)).collect::<Vec<_>>().join(","));
    out.push('\n');
    for row in &report.rows {
        out.push_str(&row.iter().map(|cell| csv_escape(cell)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

fn numeric(report: &Report, row: &[String], column: &str) -> Option<f64> {
    let index = report.columns.iter().position(|name| name == column)?;
    row.get(index)?.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn plot_rect(width: u32, height: u32) -> (f64, f64, f64, f64) {
    let left = 48.0;
    let top = 28.0;
    let right = width.saturating_sub(16) as f64;
    let bottom = height.saturating_sub(34) as f64;
    (left, top, right.max(left + 1.0), bottom.max(top + 1.0))
}

fn scale(value: f64, min: f64, max: f64, start: f64, end: f64) -> f64 {
    if (max - min).abs() < 1e-12 { (start + end) * 0.5 } else { start + (value - min) / (max - min) * (end - start) }
}

fn value_range(values: &[f64]) -> (f64, f64) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for value in values {
        if value.is_finite() {
            min = min.min(*value);
            max = max.max(*value);
        }
    }
    if !min.is_finite() || !max.is_finite() {
        (0.0, 1.0)
    } else if (max - min).abs() < 1e-12 {
        (min - 0.5, max + 0.5)
    } else {
        (min, max)
    }
}

fn access_windows(report: &Report) -> Vec<(f64, f64)> {
    report
        .rows
        .iter()
        .filter_map(|row| {
            let start = numeric(report, row, "start_minutes")?;
            let end = numeric(report, row, "end_minutes")?;
            if end >= start { Some((start, end)) } else { None }
        })
        .collect()
}

fn orbit_series(report: &Report) -> Vec<Vec<(f64, f64)>> {
    let mut series = Vec::new();
    for column in ["x_km", "y_km", "z_km"] {
        let mut points = Vec::new();
        for row in &report.rows {
            if let (Some(t), Some(value)) = (numeric(report, row, "minutes"), numeric(report, row, column)) {
                points.push((t, value));
            }
        }
        if !points.is_empty() {
            series.push(points);
        }
    }
    series
}

fn svg_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

// A plain Report has no analysis bounds. Use both endpoints, including the final stop.
// Commands use access::Table instead so that leading and trailing gaps are also known.
fn access_extent(windows: &[(f64, f64)]) -> (f64, f64) {
    let (lo, hi) = windows.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(start, stop)| (lo.min(start), hi.max(stop)));
    let extent = value_range(&[lo, hi]);
    stkcraft_trace::function_result("report::access_extent", || {
        stkcraft_trace::json!({
            "input":{"windows":windows.len(),"time_scale":"TAI","source":"report_rows"},"output":{"range_min":extent}
        })
    });
    extent
}

/// Legacy text-table chart. Returns a labelled SVG without axes when there is no numeric series.
pub fn chart_svg(report: &Report, width: u32, height: u32) -> String {
    let requested = (width, height);
    let width = width.clamp(1, MAX_CHART_PIXELS);
    let height = height.clamp(1, MAX_CHART_PIXELS);
    let (left, top, right, bottom) = plot_rect(width, height);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><rect width=\"100%\" height=\"100%\" fill=\"#060a10\"/>"
    );
    let bounded = report.rows.len() <= MAX_REPORT_ROWS;
    if bounded {
        svg.push_str(&format!(
            "<text x=\"12\" y=\"18\" fill=\"#cfe6ff\" font-family=\"sans-serif\" font-size=\"12\">{}</text>",
            svg_text(&report.title)
        ));
    }
    let access = if bounded { access_windows(report) } else { Vec::new() };
    let series = if bounded && access.is_empty() { orbit_series(report) } else { Vec::new() };
    if !access.is_empty() {
        let (x_min, x_max) = access_extent(&access);
        let row_height = (bottom - top) / access.len().max(1) as f64;
        for (index, (start, end)) in access.iter().enumerate() {
            let x0 = scale(*start, x_min, x_max, left, right);
            let x1 = scale(*end, x_min, x_max, left, right);
            let y = top + index as f64 * row_height;
            svg.push_str(&format!(
                "<rect x=\"{x0:.2}\" y=\"{y:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"#2b7a9e\" opacity=\"0.8\"/>",
                (x1 - x0).max(1.0),
                (row_height * 0.8).max(1.0)
            ));
        }
        draw_svg_axes(&mut svg, left, top, right, bottom, x_min, x_max);
    } else if !series.is_empty() {
        let all: Vec<f64> = series.iter().flat_map(|points| points.iter().map(|(_, value)| *value)).collect();
        let times: Vec<f64> = series.iter().flat_map(|points| points.iter().map(|(t, _)| *t)).collect();
        let (x_min, x_max) = value_range(&times);
        let (y_min, y_max) = value_range(&all);
        for (index, points) in series.iter().enumerate() {
            let color = ["#6fc3ff", "#ffb35c", "#9fe17b"][index.min(2)];
            let mut path = String::new();
            for (i, (t, value)) in points.iter().enumerate() {
                let x = scale(*t, x_min, x_max, left, right);
                let y = scale(*value, y_min, y_max, bottom, top);
                let segment = if i == 0 { format!("M {x:.2} {y:.2}") } else { format!(" L {x:.2} {y:.2}") };
                path.push_str(&segment);
            }
            svg.push_str(&format!("<path d=\"{path}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"1.5\"/>"));
        }
        draw_svg_axes(&mut svg, left, top, right, bottom, x_min, x_max);
    } else {
        let reason = if bounded { "No numeric series" } else { "Too many rows" };
        svg.push_str(&format!(r##"<text x="12" y="42" fill="#cfe6ff">{reason}</text>"##));
    }
    svg.push_str("</svg>");
    stkcraft_trace::function_result("report::chart_svg", || {
        stkcraft_trace::json!({
            "input":{"size_px":requested,"rows":report.rows.len(),"source":"report_rows","time_scale":"TAI"},
            "output":{"size_px":[width,height],"bytes":svg.len(),"windows":access.len(),"series":series.len()},
            "error":if !bounded {Some("too_many_rows")} else if access.is_empty()&&series.is_empty(){Some("no_series")}else{None}
        })
    });
    svg
}

fn draw_svg_axes(svg: &mut String, left: f64, top: f64, right: f64, bottom: f64, x_min: f64, x_max: f64) {
    svg.push_str(&format!(
        "<line x1=\"{left}\" y1=\"{bottom}\" x2=\"{right}\" y2=\"{bottom}\" stroke=\"#67819b\"/><line x1=\"{left}\" y1=\"{top}\" x2=\"{left}\" y2=\"{bottom}\" stroke=\"#67819b\"/>"
    ));
    for tick in 0..=5 {
        let fraction = tick as f64 / 5.0;
        let x = left + fraction * (right - left);
        let y = bottom - fraction * (bottom - top);
        svg.push_str(&format!(
            "<line x1=\"{x:.2}\" y1=\"{bottom}\" x2=\"{x:.2}\" y2=\"{:.2}\" stroke=\"#33475c\"/><text x=\"{x:.2}\" y=\"{:.2}\" fill=\"#8ba6bf\" font-size=\"9\" text-anchor=\"middle\">{:.3}</text>",
            bottom + 4.0,
            bottom + 16.0,
            x_min + fraction * (x_max - x_min)
        ));
        svg.push_str(&format!("<line x1=\"{left}\" y1=\"{y:.2}\" x2=\"{:.2}\" y2=\"{y:.2}\" stroke=\"#33475c\"/>", left + 4.0));
    }
}

fn draw_line(image: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba<u8>) {
    let width = image.width() as i32;
    let height = image.height() as i32;
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut error = dx + dy;
    let mut x = x0;
    let mut y = y0;
    for _ in 0..(dx - dy + 1).max(1) {
        if x >= 0 && y >= 0 && x < width && y < height {
            image.put_pixel(x as u32, y as u32, color);
        }
        if x == x1 && y == y1 {
            break;
        }
        let double = 2 * error;
        if double >= dy {
            error += dy;
            x += sx;
        }
        if double <= dx {
            error += dx;
            y += sy;
        }
    }
}

fn draw_rect(image: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba<u8>) {
    let width = image.width() as i32;
    let height = image.height() as i32;
    for y in y0.max(0)..y1.min(height) {
        for x in x0.max(0)..x1.min(width) {
            image.put_pixel(x as u32, y as u32, color);
        }
    }
}

// Put the six grid lines behind the data, in the same positions as the vector ticks.
// Painting a line at every pixel after the data used to erase the entire plot.
fn draw_png_axes(image: &mut RgbaImage, width: u32, height: u32) {
    let (left, top, right, bottom) = plot_rect(width, height);
    for tick in 0..=5 {
        let color = if tick == 0 || tick == 5 { Rgba([103, 129, 155, 255]) } else { Rgba([51, 71, 92, 255]) };
        let offset = f64::from(tick) / 5.0;
        let x = (left + offset * (right - left)).round() as i32;
        let y = (top + offset * (bottom - top)).round() as i32;
        draw_line(image, x, bottom as i32, x, top as i32, color);
        draw_line(image, left as i32, y, right as i32, y, color);
    }
    stkcraft_trace::function_result("report::draw_png_axes", || {
        stkcraft_trace::json!({
            "input":{"size_px":[width,height]},"output":{"bounds_px":[left,top,right,bottom],"ticks_per_axis":6}
        })
    });
}

pub fn chart_png(report: &Report, width: u32, height: u32) -> Result<Vec<u8>, ReportError> {
    let result = (|| {
        if width == 0 || height == 0 || width > MAX_CHART_PIXELS || height > MAX_CHART_PIXELS {
            return Err(ReportError::InvalidChart("width and height must be in 1..=4096"));
        }
        if report.rows.len() > MAX_REPORT_ROWS {
            return Err(ReportError::TooManyRows);
        }
        let mut image = RgbaImage::from_pixel(width, height, Rgba([6, 10, 16, 255]));
        let (left, top, right, bottom) = plot_rect(width, height);
        draw_png_axes(&mut image, width, height);
        let access = access_windows(report);
        if !access.is_empty() {
            let (x_min, x_max) = access_extent(&access);
            let row_height = (bottom - top) / access.len().max(1) as f64;
            for (index, (start, end)) in access.iter().enumerate() {
                let x0 = scale(*start, x_min, x_max, left, right) as i32;
                let x1 = scale(*end, x_min, x_max, left, right) as i32;
                let y0 = (top + index as f64 * row_height) as i32;
                let y1 = (top + (index as f64 + 0.8) * row_height) as i32;
                draw_rect(&mut image, x0, y0, x1.max(x0 + 1), y1, Rgba([43, 122, 158, 255]));
            }
        } else {
            let series = orbit_series(report);
            if !series.is_empty() {
                let all: Vec<f64> = series.iter().flat_map(|points| points.iter().map(|(_, value)| *value)).collect();
                let times: Vec<f64> = series.iter().flat_map(|points| points.iter().map(|(t, _)| *t)).collect();
                let (x_min, x_max) = value_range(&times);
                let (y_min, y_max) = value_range(&all);
                let colors = [Rgba([111, 195, 255, 255]), Rgba([255, 179, 92, 255]), Rgba([159, 225, 123, 255])];
                for (index, points) in series.iter().enumerate() {
                    let color = colors[index.min(2)];
                    for pair in points.windows(2) {
                        let (t0, v0) = pair[0];
                        let (t1, v1) = pair[1];
                        draw_line(
                            &mut image,
                            scale(t0, x_min, x_max, left, right) as i32,
                            scale(v0, y_min, y_max, bottom, top) as i32,
                            scale(t1, x_min, x_max, left, right) as i32,
                            scale(v1, y_min, y_max, bottom, top) as i32,
                            color,
                        );
                    }
                }
            } else {
                return Err(ReportError::InvalidChart("no numeric series"));
            }
        }
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(image)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .map_err(|error| ReportError::Render(error.to_string()))?;
        Ok(bytes)
    })();
    stkcraft_trace::function_result("report::chart_png", || {
        stkcraft_trace::json!({
            "input":{"size_px":[width,height],"rows":report.rows.len(),"source":"report_rows","time_scale":"TAI"},
            "output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub fn chart_png_file(report: &Report, width: u32, height: u32, path: &std::path::Path) -> Result<(), ReportError> {
    let bytes = chart_png(report, width, height)?;
    std::fs::write(path, bytes).map_err(|error| ReportError::Render(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_request(kind: ReportKind, target: &str) -> ReportRequest {
        ReportRequest { kind, target: target.to_string(), from_minutes: 0.0, to_minutes: 60.0 }
    }

    #[test]
    fn orbit_report_has_numeric_rows() {
        let scenario = Scenario::sample();
        let name = scenario.object_names().first().cloned().unwrap_or_default();
        let report = generate(&scenario, &[], &sample_request(ReportKind::Orbit, &name)).unwrap();
        assert!(!report.rows.is_empty());
        assert_eq!(report.columns.len(), 7);
        assert!(to_csv(&report).contains("x_km"));
    }

    #[test]
    fn mission_state_identity_orbit_rejects_same_host_substitutions_at_bounds_and_interior() {
        let scenario = Scenario::sample();
        let request = sample_request(ReportKind::Orbit, "ISS (ZARYA)");
        generate(&scenario, &[], &request).unwrap();
        for (fault, bound) in [(0.0, Some("start")), (60.0, Some("stop")), (24.0, None)] {
            let resolver = |target: &str, frame, minutes| {
                let returned = if minutes == fault { "GPS BIIR-5" } else { target };
                scenario.object_state(returned, frame, minutes)
            };
            let error = generate_with_resolver(&scenario, &[], &request, &resolver).unwrap_err();
            assert!(error.to_string().contains("wrong object"), "{error}");
            assert_eq!(failed_minutes(&error), Some(fault));
            match error {
                ReportError::Dependency { bound: actual, .. } => assert_eq!(bound, Some(actual)),
                ReportError::InteriorDependency { .. } => assert!(bound.is_none()),
                other => panic!("unexpected error at {fault} min: {other}"),
            }
        }
    }

    #[test]
    fn mission_state_identity_orbit_rejects_heliocentric_row_at_requested_epoch() {
        let scenario = Scenario::sample();
        let request = sample_request(ReportKind::Orbit, "ISS (ZARYA)");
        let resolver = |target: &str, frame, minutes| {
            if minutes == 24.0 {
                scenario.object_state_in_origin(target, frame, minutes, stkcraft_scenario::Origin::Heliocentric)
            } else {
                scenario.object_state(target, frame, minutes)
            }
        };
        let error = generate_with_resolver(&scenario, &[], &request, &resolver).unwrap_err();
        assert!(error.to_string().contains("wrong origin"), "{error}");
        assert!(matches!(error, ReportError::InteriorDependency { minutes: 24.0, .. }), "{error}");
    }

    #[test]
    fn mission_foundation_orbit_checks_declared_host_at_bounds_and_interior() {
        use stkcraft_scenario::{BodyId, CentralBody};

        let mut scenario = Scenario::sample();
        scenario.central_body = CentralBody::Earth;
        let name = "Private-Lunar-Base";
        scenario.add_facility_on_body(name, BodyId::Moon, 10.0, 20.0, 0.5, None).unwrap();
        let request = sample_request(ReportKind::Orbit, name);
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let report = generate(&scenario, &[], &request).unwrap();
        assert_eq!(report.rows.len(), ORBIT_REPORT_SAMPLES + 1);
        for (failed, bound) in [(0.0, Some("start")), (60.0, Some("stop")), (24.0, None)] {
            let result = generate_with_resolver(&scenario, &[], &request, &|target, frame, minutes| {
                assert_eq!(frame, Frame::Icrf);
                let mut state = scenario.object_state(target, frame, minutes)?;
                assert_eq!(state.parent_body, BodyId::Moon);
                if minutes == failed {
                    state.parent_body = BodyId::Earth;
                }
                Ok(state)
            });
            let source = match result {
                Err(ReportError::Dependency { bound: actual, minutes, source }) if Some(actual) == bound && minutes == failed => source,
                Err(ReportError::InteriorDependency { minutes, source }) if bound.is_none() && minutes == failed => source,
                _ => panic!("expected a dependency failure at {failed} min"),
            };
            assert!(matches!(*source, ReportError::State { source: ScenarioError::InvalidValue(_), .. }));
        }
        drop(guard);
        let records = sink.0.lock().unwrap();
        assert!(records.iter().all(|record| !record.to_string().contains(name)));
        let id = scenario.object(name).unwrap().id();
        for function in ["report::preflight", "report::orbit_report"] {
            assert!(records.iter().any(|r| r["function"] == function && r["input"]["object_id"] == id && r["input"]["origin"] == "geocentric"));
        }
        let traced: Vec<_> = records.iter().filter(|record| record["function"] == "report::orbit_report").collect();
        assert_eq!(traced.len(), 4);
        assert_eq!(traced[0]["output"]["rows"], ORBIT_REPORT_SAMPLES + 1);
        for record in &traced {
            assert_eq!(record["input"]["expected_body_naif_id"], 301);
            assert_eq!(record["input"]["frame"], "ICRF");
            assert_eq!(record["input"]["time_scale"], "TAI");
        }
        for (record, minute) in traced[1..].iter().zip([0.0, 60.0, 24.0]) {
            assert_eq!(record["error"], "dependency");
            assert_eq!(record["failed_at_minutes"], minute);
        }
    }

    #[test]
    fn orbit_report_rejects_incompatible_or_non_finite_states() {
        let scenario = Scenario::sample();
        let name = scenario.object_names().first().cloned().unwrap_or_default();
        let request = sample_request(ReportKind::Orbit, &name);
        let wrong_frame = |name: &str, _frame: Frame, minutes: f64| scenario.object_state(name, Frame::Ecef, minutes);
        assert!(generate_with_resolver(&scenario, &[], &request, &wrong_frame).unwrap_err().to_string().contains("frame"));
        let non_finite = |name: &str, frame: Frame, minutes: f64| {
            let mut state = scenario.object_state(name, frame, minutes)?;
            state.position.x = f64::INFINITY;
            Ok(state)
        };
        assert!(generate_with_resolver(&scenario, &[], &request, &non_finite).unwrap_err().to_string().contains("non-finite"));
    }

    /// A target state missing at a bound fails before any interior sample and names the bound; one
    /// missing only inside the range names the minute it failed at; no partial report is returned.
    #[test]
    fn orbit_report_preflights_its_bounds_and_names_interior_failures() {
        let scenario = Scenario::sample();
        let name = scenario.object_names().first().cloned().unwrap_or_default();
        let request = sample_request(ReportKind::Orbit, &name);
        let calls = std::cell::Cell::new(0_usize);
        let failing_when = |fails: fn(f64) -> bool| {
            let scenario = &scenario;
            let calls = &calls;
            move |name: &str, frame: Frame, minutes: f64| {
                calls.set(calls.get() + 1);
                if fails(minutes) {
                    return Err(ScenarioError::InvalidValue("host coverage ends".into()));
                }
                scenario.object_state(name, frame, minutes)
            }
        };
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let stop = generate_with_resolver(&scenario, &[], &request, &failing_when(|minutes| minutes > 50.0)).unwrap_err();
        let stop_calls = calls.get();
        let start = generate_with_resolver(&scenario, &[], &request, &failing_when(|minutes| minutes < 1.0)).unwrap_err();
        // The grid is 0, 6, ..., 60 minutes, so only the sample at minute 24 lies in (20, 25).
        let inside = generate_with_resolver(&scenario, &[], &request, &failing_when(|minutes| minutes > 20.0 && minutes < 25.0)).unwrap_err();
        let report = generate_with_resolver(&scenario, &[], &request, &|name, frame, minutes| scenario.object_state(name, frame, minutes)).unwrap();
        drop(guard);
        assert!(matches!(&stop, ReportError::Dependency { bound: "stop", minutes, .. } if *minutes == 60.0), "{stop}");
        assert!(stop_calls <= 2, "{stop_calls} resolver calls; interior samples were evaluated before the stop bound");
        let text = stop.to_string();
        assert!(text.contains("report dependency unavailable at the stop bound (60 min)") && text.contains("host coverage ends"), "{text}");
        assert!(matches!(&start, ReportError::Dependency { bound: "start", minutes, .. } if *minutes == 0.0), "{start}");
        match &inside {
            ReportError::InteriorDependency { minutes, source } => {
                assert_eq!(*minutes, 24.0);
                assert!(matches!(source.as_ref(), ReportError::State { .. }), "{source}");
            }
            other => panic!("expected an interior dependency error, got {other}"),
        }
        assert!(inside.to_string().contains("inside the interval at 24 min"), "{inside}");
        assert_eq!(report.rows.len(), ORBIT_REPORT_SAMPLES + 1);
        let records = sink.0.lock().unwrap();
        let named = |function: &str| records.iter().filter(|record| record["function"] == function).cloned().collect::<Vec<_>>();
        let preflight: Vec<String> = named("report::preflight")
            .iter()
            .map(|record| {
                let bound = record["input"]["bound"].as_str().unwrap_or("?");
                let outcome = if record["output"]["available"] == true { "ok" } else { record["error"].as_str().unwrap_or("?") };
                format!("{bound}:{outcome}")
            })
            .collect();
        assert_eq!(preflight, ["start:ok", "stop:state", "start:state", "start:ok", "stop:ok", "start:ok", "stop:ok"]);
        let generated = named("report::generate_with_resolver");
        let classes: Vec<&str> = generated.iter().filter_map(|record| record["error"].as_str()).collect();
        assert_eq!(classes, ["dependency", "dependency", "dependency"]);
        let failed: Vec<Option<f64>> = generated.iter().map(|record| record["failed_at_minutes"].as_f64()).collect();
        assert_eq!(failed, [Some(60.0), Some(0.0), Some(24.0), None]);
        assert_eq!(generated[3]["output"]["rows"], ORBIT_REPORT_SAMPLES + 1);
        assert_eq!(generated[0]["input"]["kind"], "orbit");
        for record in records.iter() {
            let text = record.to_string();
            assert!(!text.contains(name.as_str()) && !text.contains("coverage ends"), "name or error text in trace: {text}");
        }
    }

    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn orbit_sample_grid_is_even_bounded_and_traced() {
        let request = sample_request(ReportKind::Orbit, "unused");
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let times = orbit_sample_minutes(&request).unwrap();
        assert!(orbit_sample_minutes(&ReportRequest { from_minutes: 10.0, to_minutes: 10.0, ..request.clone() }).is_err());
        assert!(orbit_sample_minutes(&ReportRequest { to_minutes: f64::NAN, ..request.clone() }).is_err());
        assert!(orbit_sample_minutes(&ReportRequest { from_minutes: -f64::MAX, to_minutes: f64::MAX, ..request.clone() }).is_err());
        drop(guard);
        assert_eq!(times.len(), ORBIT_REPORT_SAMPLES + 1);
        assert_eq!(times.first().copied(), Some(0.0));
        assert_eq!(times.last().copied(), Some(60.0));
        for pair in times.windows(2) {
            assert!((pair[1] - pair[0] - 6.0).abs() < 1e-12, "{times:?}");
        }
        let records = sink.0.lock().unwrap();
        let traced: Vec<_> = records.iter().filter(|record| record["function"] == "report::orbit_sample_minutes").collect();
        assert!(traced.iter().any(|record| record["output"]["minutes"].as_array().map(Vec::len) == Some(ORBIT_REPORT_SAMPLES + 1)));
        assert!(traced.iter().any(|record| record["error"].is_string() && record["input"]["time_scale"] == "TAI"));
    }

    #[test]
    fn orbit_report_rows_follow_the_shared_grid() {
        let scenario = Scenario::sample();
        let name = scenario.object_names().first().cloned().unwrap_or_default();
        let request = ReportRequest { from_minutes: 3.0, to_minutes: 53.0, ..sample_request(ReportKind::Orbit, &name) };
        let report = generate(&scenario, &[], &request).unwrap();
        let column: Vec<String> = report.rows.iter().map(|row| row[0].clone()).collect();
        let expected: Vec<String> = orbit_sample_minutes(&request).unwrap().iter().map(|time| format!("{time:.3}")).collect();
        assert_eq!(column, expected);
    }

    #[test]
    fn access_report_and_empty_result() {
        let scenario = Scenario::sample();
        let windows = vec![AccessWindow { start_minutes: 1.0, stop_minutes: 3.0 }, AccessWindow { start_minutes: 5.0, stop_minutes: 6.5 }];
        let request = sample_request(ReportKind::Access, "unused");
        let report = generate(&scenario, &windows, &request).unwrap();
        assert_eq!(report.rows.len(), 2);
        let empty = generate(&scenario, &[], &request).unwrap();
        assert!(empty.rows.is_empty());
        assert_eq!(empty.columns, report.columns);
        assert!(empty.title.contains("none"));
    }

    #[test]
    fn object_report_and_unknown_target() {
        let scenario = Scenario::sample();
        let report = generate(&scenario, &[], &sample_request(ReportKind::Object, "missing")).unwrap();
        assert!(!report.rows.is_empty());
        let bad = sample_request(ReportKind::Orbit, "missing");
        assert!(matches!(generate(&scenario, &[], &bad), Err(ReportError::UnknownTarget(_))));
    }

    #[test]
    fn csv_escapes_and_txt_sanitizes() {
        let report = Report {
            title: "a,b".to_string(),
            columns: vec!["plain".to_string(), "quoted".to_string()],
            rows: vec![vec!["a,b".to_string(), "he said \"hi\"".to_string()], vec!["line\nbreak".to_string(), "tab\there".to_string()]],
        };
        let csv = to_csv(&report);
        assert!(csv.contains("\"a,b\""));
        assert!(csv.contains("\"he said \"\"hi\"\"\""));
        let txt = to_txt(&report);
        assert_eq!(txt.lines().next(), Some("a,b"));
        assert!(txt.contains("line break"));
        assert!(txt.contains("tab here"));
    }

    #[test]
    fn svg_and_png_charts_render() {
        let scenario = Scenario::sample();
        let name = scenario.object_names().first().cloned().unwrap_or_default();
        let report = generate(&scenario, &[], &sample_request(ReportKind::Orbit, &name)).unwrap();
        let svg = chart_svg(&report, 320, 200);
        assert!(svg.contains("<path"));
        assert!(svg.contains("<line"));
        assert!(svg.contains("<text"));
        let png = chart_png(&report, 320, 200).unwrap();
        assert_eq!(png.get(..8), Some([137, 80, 78, 71, 13, 10, 26, 10].as_slice()));
        assert!(matches!(chart_png(&report, 0, 10), Err(ReportError::InvalidChart(_))));
    }

    #[test]
    fn chart_row_limit_is_enforced() {
        let report =
            Report { title: "big".to_string(), columns: vec!["minutes".to_string()], rows: vec![vec!["0".to_string()]; MAX_REPORT_ROWS + 1] };
        assert!(matches!(chart_png(&report, 64, 64), Err(ReportError::TooManyRows)));
    }

    #[test]
    fn legacy_chart_uses_both_window_endpoints_and_rejects_missing_series() {
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let scenario = Scenario::sample();
        let windows = vec![AccessWindow { start_minutes: 0.0, stop_minutes: 10.0 }, AccessWindow { start_minutes: 20.0, stop_minutes: 30.0 }];
        let report = generate(&scenario, &windows, &sample_request(ReportKind::Access, "x")).unwrap();
        let svg = chart_svg(&report, 320, 200);
        assert!(svg.contains(">30.000</text>"));
        let image = image::load_from_memory(&chart_png(&report, 320, 200).unwrap()).unwrap().into_rgba8();
        // Inner plot spans x=48..304, so the last third contains the second window.
        assert_eq!(image.get_pixel(250, 120).0, [43, 122, 158, 255]);
        assert_eq!(image.get_pixel(310, 120).0, [6, 10, 16, 255]);
        let inventory = generate(&scenario, &[], &sample_request(ReportKind::Object, "x")).unwrap();
        assert!(!chart_svg(&inventory, 320, 200).contains("<line"));
        assert!(matches!(chart_png(&inventory, 320, 200), Err(ReportError::InvalidChart(_))));
        drop(guard);
        let records = sink.0.lock().unwrap();
        for name in ["report::chart_svg", "report::chart_png"] {
            assert!(records.iter().any(|r| r["function"] == name && r["error"].is_null() && r["output"]["bytes"].is_number()));
            assert!(records.iter().any(|r| r["function"] == name && r["error"].is_string()));
        }
        assert!(records.iter().any(|r| r["function"] == "report::draw_png_axes" && r["output"]["ticks_per_axis"] == 6));
        assert!(records.iter().any(|r| r["function"] == "report::access_extent" && r["output"]["range_min"] == stkcraft_trace::json!([0.0, 30.0])));
    }

    #[test]
    fn access_chart_has_blocks() {
        let scenario = Scenario::sample();
        let windows = vec![AccessWindow { start_minutes: 0.0, stop_minutes: 10.0 }, AccessWindow { start_minutes: 20.0, stop_minutes: 30.0 }];
        let report = generate(&scenario, &windows, &sample_request(ReportKind::Access, "x")).unwrap();
        let svg = chart_svg(&report, 320, 200);
        assert!(svg.contains("<rect"));
        let png = chart_png(&report, 320, 200).unwrap();
        assert_eq!(png.get(..8), Some([137, 80, 78, 71, 13, 10, 26, 10].as_slice()));
    }
}
