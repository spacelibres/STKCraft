//! Reports and charts: text/CSV tables, orbit and access charts as SVG and PNG. Pure Rust,
//! bounded output, no panics on hostile input. PNG text is omitted (lines only); SVG uses text.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use stkcraft_access::AccessWindow;
use stkcraft_frames::Frame;
use stkcraft_scenario::{ObjectRef, Scenario, ScenarioError, StateResolver, resolve_checked};
use thiserror::Error;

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
        ReportKind::Access => access_report(windows),
        ReportKind::Object => object_report(scenario),
    }
}

/// Number of intervals in an orbit report; the report has one more row than this.
pub const ORBIT_REPORT_SAMPLES: usize = 10;

/// The single sample grid of an orbit report, in minutes after the scenario epoch (TAI).
/// Callers that annotate report rows use this grid instead of rebuilding it.
/// DEBUG contract `report::orbit_sample_minutes`: range and sample count in; times or error out.
pub fn orbit_sample_minutes(request: &ReportRequest) -> Result<Vec<f64>, ReportError> {
    let result = orbit_sample_minutes_untraced(request);
    stkcraft_trace::function_result("report::orbit_sample_minutes", || {
        stkcraft_trace::json!({
            "input": {"from_minutes": request.from_minutes, "to_minutes": request.to_minutes, "samples": ORBIT_REPORT_SAMPLES, "time_scale": "TAI"},
            "output": {"minutes": result.as_ref().ok()},
            "error": result.as_ref().err().map(ToString::to_string),
        })
    });
    result
}

fn orbit_sample_minutes_untraced(request: &ReportRequest) -> Result<Vec<f64>, ReportError> {
    if !request.from_minutes.is_finite() || !request.to_minutes.is_finite() || request.to_minutes <= request.from_minutes {
        return Err(ReportError::InvalidRequest("time range must be finite and increasing"));
    }
    let span = request.to_minutes - request.from_minutes;
    let times: Vec<f64> = (0..=ORBIT_REPORT_SAMPLES).map(|index| request.from_minutes + span * index as f64 / ORBIT_REPORT_SAMPLES as f64).collect();
    if times.iter().any(|time| !time.is_finite()) {
        return Err(ReportError::InvalidRequest("time range must be finite and increasing"));
    }
    Ok(times)
}

/// Resolve the orbit-report target at the first and last report time, through the path the rows
/// use, before any interior sample, so a missing state dependency (GM, host source, kernel
/// coverage) fails at once and names the bound. DEBUG contract `report::preflight`: bound, minutes
/// from the scenario epoch (TAI), frame and report kind in; `available` or the error class out.
fn orbit_preflight(request: &ReportRequest, times: &[f64], resolver: &StateResolver<'_>) -> Result<(), ReportError> {
    for (bound, minutes) in [("start", times.first()), ("stop", times.last())] {
        let Some(&minutes) = minutes else { continue };
        let result = resolve_checked(resolver, &request.target, Frame::Icrf, minutes)
            .map(|_| ())
            .map_err(|source| ReportError::State { target: request.target.clone(), source });
        stkcraft_trace::function_result("report::preflight", || {
            let input = stkcraft_trace::json!({"bound": bound, "minutes_from_scenario_epoch": minutes, "time_scale": "TAI", "frame": "ICRF",
                "kind": "orbit"});
            match &result {
                Ok(()) => stkcraft_trace::json!({"input": input, "output": {"available": true}}),
                Err(error) => stkcraft_trace::json!({"input": input, "error": error_class(error)}),
            }
        });
        result.map_err(|source| ReportError::Dependency { bound, minutes, source: Box::new(source) })?;
    }
    Ok(())
}

fn orbit_report(scenario: &Scenario, request: &ReportRequest, resolver: &StateResolver<'_>) -> Result<Report, ReportError> {
    let times = orbit_sample_minutes(request)?;
    let target = scenario.object(&request.target).ok_or_else(|| ReportError::UnknownTarget(request.target.clone()))?;
    if matches!(target, ObjectRef::Sensor(_)) {
        return Err(ReportError::NoState(request.target.clone()));
    }
    orbit_preflight(request, &times, resolver)?;
    let mut report = Report {
        title: format!("Orbit state: {}", request.target),
        columns: vec![
            "minutes".to_string(),
            "x_km".to_string(),
            "y_km".to_string(),
            "z_km".to_string(),
            "vx_km_s".to_string(),
            "vy_km_s".to_string(),
            "vz_km_s".to_string(),
        ],
        rows: Vec::new(),
    };
    for t in times {
        let state = resolve_checked(resolver, &request.target, Frame::Icrf, t).map_err(|source| ReportError::InteriorDependency {
            minutes: t,
            source: Box::new(ReportError::State { target: request.target.clone(), source }),
        })?;
        report.rows.push(vec![
            format!("{t:.3}"),
            format!("{:.3}", state.position.x),
            format!("{:.3}", state.position.y),
            format!("{:.3}", state.position.z),
            format!("{:.6}", state.velocity.x),
            format!("{:.6}", state.velocity.y),
            format!("{:.6}", state.velocity.z),
        ]);
    }
    if report.rows.is_empty() {
        return Err(ReportError::Empty);
    }
    Ok(report)
}

fn access_report(windows: &[AccessWindow]) -> Result<Report, ReportError> {
    if windows.len() > MAX_REPORT_ROWS {
        return Err(ReportError::TooManyRows);
    }
    let mut report = Report {
        title: "Access windows".to_string(),
        columns: vec!["start_minutes".to_string(), "end_minutes".to_string(), "duration_minutes".to_string()],
        rows: Vec::new(),
    };
    for window in windows {
        if !window.start_minutes.is_finite() || !window.stop_minutes.is_finite() || window.stop_minutes < window.start_minutes {
            return Err(ReportError::InvalidRequest("access window is invalid"));
        }
        report.rows.push(vec![
            format!("{:.3}", window.start_minutes),
            format!("{:.3}", window.stop_minutes),
            format!("{:.3}", window.stop_minutes - window.start_minutes),
        ]);
    }
    if report.rows.is_empty() {
        return Err(ReportError::Empty);
    }
    Ok(report)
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

pub fn chart_svg(report: &Report, width: u32, height: u32) -> String {
    let width = width.clamp(1, MAX_CHART_PIXELS);
    let height = height.clamp(1, MAX_CHART_PIXELS);
    let (left, top, right, bottom) = plot_rect(width, height);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><rect width=\"100%\" height=\"100%\" fill=\"#060a10\"/>"
    );
    svg.push_str(&format!("<text x=\"12\" y=\"18\" fill=\"#cfe6ff\" font-family=\"sans-serif\" font-size=\"12\">{}</text>", svg_text(&report.title)));
    let access = access_windows(report);
    let series = orbit_series(report);
    if !access.is_empty() {
        let starts = access.iter().map(|(start, _)| *start).collect::<Vec<_>>();
        let ends = access.iter().map(|(end, _)| *end).collect::<Vec<_>>();
        let (x_min, x_max) =
            value_range(&[starts.iter().copied().fold(f64::INFINITY, f64::min), ends.iter().copied().fold(f64::NEG_INFINITY, f64::max)]);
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
        draw_svg_axes(&mut svg, left, top, right, bottom, 0.0, 1.0);
    }
    svg.push_str("</svg>");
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

fn draw_png_axes(image: &mut RgbaImage, width: u32, height: u32, x_min: f64, x_max: f64) {
    let (left, top, right, bottom) = plot_rect(width, height);
    let axis = Rgba([103, 129, 155, 255]);
    let tick = Rgba([51, 71, 92, 255]);
    for x in left as i32..=right as i32 {
        draw_line(image, x, bottom as i32, x, top as i32, if x == left as i32 || x == right as i32 { axis } else { tick });
    }
    for y in top as i32..=bottom as i32 {
        draw_line(image, left as i32, y, right as i32, y, if y == bottom as i32 || y == top as i32 { axis } else { tick });
    }
    let _ = (x_min, x_max);
}

pub fn chart_png(report: &Report, width: u32, height: u32) -> Result<Vec<u8>, ReportError> {
    if width == 0 || height == 0 || width > MAX_CHART_PIXELS || height > MAX_CHART_PIXELS {
        return Err(ReportError::InvalidChart("width and height must be in 1..=4096"));
    }
    if report.rows.len() > MAX_REPORT_ROWS {
        return Err(ReportError::TooManyRows);
    }
    let mut image = RgbaImage::from_pixel(width, height, Rgba([6, 10, 16, 255]));
    let (left, top, right, bottom) = plot_rect(width, height);
    let access = access_windows(report);
    if !access.is_empty() {
        let starts = access.iter().map(|(start, _)| *start).collect::<Vec<_>>();
        let ends = access.iter().map(|(end, _)| *end).collect::<Vec<_>>();
        let (x_min, x_max) =
            value_range(&[starts.iter().copied().fold(f64::INFINITY, f64::min), ends.iter().copied().fold(f64::NEG_INFINITY, f64::max)]);
        let row_height = (bottom - top) / access.len().max(1) as f64;
        for (index, (start, end)) in access.iter().enumerate() {
            let x0 = scale(*start, x_min, x_max, left, right) as i32;
            let x1 = scale(*end, x_min, x_max, left, right) as i32;
            let y0 = (top + index as f64 * row_height) as i32;
            let y1 = (top + (index as f64 + 0.8) * row_height) as i32;
            draw_rect(&mut image, x0, y0, x1.max(x0 + 1), y1, Rgba([43, 122, 158, 255]));
        }
        draw_png_axes(&mut image, width, height, x_min, x_max);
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
            draw_png_axes(&mut image, width, height, x_min, x_max);
        } else {
            draw_png_axes(&mut image, width, height, 0.0, 1.0);
        }
    }
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .map_err(|error| ReportError::Render(error.to_string()))?;
    Ok(bytes)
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
    fn access_report_and_empty_error() {
        let scenario = Scenario::sample();
        let windows = vec![AccessWindow { start_minutes: 1.0, stop_minutes: 3.0 }, AccessWindow { start_minutes: 5.0, stop_minutes: 6.5 }];
        let request = sample_request(ReportKind::Access, "unused");
        let report = generate(&scenario, &windows, &request).unwrap();
        assert_eq!(report.rows.len(), 2);
        assert!(matches!(generate(&scenario, &[], &request), Err(ReportError::Empty)));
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
