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
}

impl ReportError {
    /// Avoid logging user-provided names and report content in error messages.
    fn diagnostic_kind(&self) -> &'static str {
        match self {
            Self::UnknownTarget(_) => "unknown_target",
            Self::NoState(_) => "no_state",
            Self::State { .. } => "state",
            Self::Empty => "empty",
            Self::InvalidRequest(_) => "invalid_request",
            Self::TooManyRows => "too_many_rows",
            Self::InvalidChart(_) => "invalid_chart",
            Self::Render(_) => "render",
        }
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

pub fn generate(scenario: &Scenario, windows: &[AccessWindow], request: &ReportRequest) -> Result<Report, ReportError> {
    stkcraft_trace::function(
        "report::generate",
        || stkcraft_trace::json!({"kind":format!("{:?}",request.kind),"target_redacted":true,"from_minutes":stkcraft_trace::number(request.from_minutes),"to_minutes":stkcraft_trace::number(request.to_minutes),"window_count":windows.len()}),
        || generate_with_resolver(scenario, windows, request, &|name, frame, minutes| scenario.object_state(name, frame, minutes)),
        |value| match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","rows":v.rows.len(),"columns":v.columns.len(),"contents_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":e.diagnostic_kind()}),
        },
    )
}

pub fn generate_with_resolver(
    scenario: &Scenario,
    windows: &[AccessWindow],
    request: &ReportRequest,
    resolver: &StateResolver<'_>,
) -> Result<Report, ReportError> {
    stkcraft_trace::function(
        "report::generate_with_resolver",
        || stkcraft_trace::json!({"kind":format!("{:?}",request.kind),"target_redacted":true,"from_minutes":stkcraft_trace::number(request.from_minutes),"to_minutes":stkcraft_trace::number(request.to_minutes),"window_count":windows.len(),"resolver":"provided"}),
        || match request.kind {
            ReportKind::Orbit => orbit_report(scenario, request, resolver),
            ReportKind::Access => access_report(windows),
            ReportKind::Object => object_report(scenario),
        },
        |value| match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","rows":v.rows.len(),"columns":v.columns.len(),"contents_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":e.diagnostic_kind()}),
        },
    )
}

fn orbit_report(scenario: &Scenario, request: &ReportRequest, resolver: &StateResolver<'_>) -> Result<Report, ReportError> {
    stkcraft_trace::function(
        "report::orbit_report",
        || stkcraft_trace::json!({"kind":format!("{:?}",request.kind),"target_redacted":true,"from_minutes":stkcraft_trace::number(request.from_minutes),"to_minutes":stkcraft_trace::number(request.to_minutes),"resolver":"provided"}),
        || {
            if !request.from_minutes.is_finite() || !request.to_minutes.is_finite() || request.to_minutes <= request.from_minutes {
                return Err(ReportError::InvalidRequest("time range must be finite and increasing"));
            }
            let target = scenario.object(&request.target).ok_or_else(|| ReportError::UnknownTarget(request.target.clone()))?;
            if matches!(target, ObjectRef::Sensor(_)) {
                return Err(ReportError::NoState(request.target.clone()));
            }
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
            let samples = 10usize;
            for index in 0..=samples {
                let t = request.from_minutes + (request.to_minutes - request.from_minutes) * index as f64 / samples as f64;
                let state = resolve_checked(resolver, &request.target, Frame::Icrf, t)
                    .map_err(|source| ReportError::State { target: request.target.clone(), source })?;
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
        },
        |value| match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","rows":v.rows.len(),"columns":v.columns.len(),"contents_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":e.diagnostic_kind()}),
        },
    )
}

fn access_report(windows: &[AccessWindow]) -> Result<Report, ReportError> {
    stkcraft_trace::function(
        "report::access_report",
        || stkcraft_trace::json!({"window_count":windows.len(),"window_prefix":windows.iter().take(64).map(|v|[v.start_minutes,v.stop_minutes]).collect::<Vec<_>>(),"truncated":windows.len()>64}),
        || {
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
        },
        |value| match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","rows":v.rows.len(),"columns":v.columns.len(),"contents_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":e.diagnostic_kind()}),
        },
    )
}

fn object_report(scenario: &Scenario) -> Result<Report, ReportError> {
    stkcraft_trace::function(
        "report::object_report",
        || stkcraft_trace::json!({"object_count":scenario.total_objects()}),
        || {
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
        },
        |value| match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","rows":v.rows.len(),"columns":v.columns.len(),"contents_redacted":true}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":e.diagnostic_kind()}),
        },
    )
}

fn csv_escape(value: &str) -> String {
    stkcraft_trace::function(
        "report::csv_escape",
        || stkcraft_trace::json!({"input_redacted":true}),
        || {
            if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
                format!("\"{}\"", value.replace('"', "\"\""))
            } else {
                value.to_string()
            }
        },
        |_value| stkcraft_trace::json!({"output_redacted":true}),
    )
}

fn txt_escape(value: &str) -> String {
    stkcraft_trace::function(
        "report::txt_escape",
        || stkcraft_trace::json!({"input_redacted":true}),
        || value.replace(['\t', '\n', '\r'], " "),
        |_value| stkcraft_trace::json!({"output_redacted":true}),
    )
}

pub fn to_txt(report: &Report) -> String {
    stkcraft_trace::function(
        "report::to_txt",
        || stkcraft_trace::json!({"row_count":report.rows.len(),"column_count":report.columns.len()}),
        || {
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
        },
        |value| stkcraft_trace::json!({"output_bytes":value.len(),"content_redacted":true}),
    )
}

pub fn to_csv(report: &Report) -> String {
    stkcraft_trace::function(
        "report::to_csv",
        || stkcraft_trace::json!({"row_count":report.rows.len(),"column_count":report.columns.len()}),
        || {
            let mut out = String::new();
            out.push_str(&report.columns.iter().map(|column| csv_escape(column)).collect::<Vec<_>>().join(","));
            out.push('\n');
            for row in &report.rows {
                out.push_str(&row.iter().map(|cell| csv_escape(cell)).collect::<Vec<_>>().join(","));
                out.push('\n');
            }
            out
        },
        |value| stkcraft_trace::json!({"output_bytes":value.len(),"content_redacted":true}),
    )
}

fn numeric(report: &Report, row: &[String], column: &str) -> Option<f64> {
    stkcraft_trace::function(
        "report::numeric",
        || stkcraft_trace::json!({"row_columns":row.len(),"column_redacted":true}),
        || {
            let index = report.columns.iter().position(|name| name == column)?;
            row.get(index)?.parse::<f64>().ok().filter(|value| value.is_finite())
        },
        |value| stkcraft_trace::json!({"value":value.map(stkcraft_trace::number)}),
    )
}

fn plot_rect(width: u32, height: u32) -> (f64, f64, f64, f64) {
    stkcraft_trace::function(
        "report::plot_rect",
        || stkcraft_trace::json!({"width":width,"height":height}),
        || {
            let left = 48.0;
            let top = 28.0;
            let right = width.saturating_sub(16) as f64;
            let bottom = height.saturating_sub(34) as f64;
            (left, top, right.max(left + 1.0), bottom.max(top + 1.0))
        },
        |value| stkcraft_trace::json!({"rectangle":value}),
    )
}

fn scale(value: f64, min: f64, max: f64, start: f64, end: f64) -> f64 {
    stkcraft_trace::function(
        "report::scale",
        || stkcraft_trace::json!({"value":stkcraft_trace::number(value),"min":stkcraft_trace::number(min),"max":stkcraft_trace::number(max),"start":stkcraft_trace::number(start),"end":stkcraft_trace::number(end)}),
        || {
            if (max - min).abs() < 1e-12 { (start + end) * 0.5 } else { start + (value - min) / (max - min) * (end - start) }
        },
        |value| stkcraft_trace::json!({"result":stkcraft_trace::number(*value)}),
    )
}

fn value_range(values: &[f64]) -> (f64, f64) {
    stkcraft_trace::function(
        "report::value_range",
        || stkcraft_trace::json!({"count":values.len(),"prefix":values.iter().take(64).map(|v|stkcraft_trace::number(*v)).collect::<Vec<_>>(),"truncated":values.len()>64}),
        || {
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
        },
        |value| stkcraft_trace::json!({"minimum":stkcraft_trace::number(value.0),"maximum":stkcraft_trace::number(value.1)}),
    )
}

fn access_windows(report: &Report) -> Vec<(f64, f64)> {
    let __trace = stkcraft_trace::begin("report::access_windows", || stkcraft_trace::json!({"rows":report.rows.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Vec<(f64, f64)> = (|| {
        report
            .rows
            .iter()
            .filter_map(|row| {
                let start = numeric(report, row, "start_minutes")?;
                let end = numeric(report, row, "end_minutes")?;
                if end >= start { Some((start, end)) } else { None }
            })
            .collect()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"count":value.len(),"windows":value.iter().take(64).collect::<Vec<_>>(),"truncated":value.len()>64})
    });
    __result
}

fn orbit_series(report: &Report) -> Vec<Vec<(f64, f64)>> {
    let __trace = stkcraft_trace::begin("report::orbit_series", || stkcraft_trace::json!({"rows":report.rows.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"series":value.len(),"point_counts":value.iter().map(Vec::len).collect::<Vec<_>>()})
    });
    __result
}

fn svg_text(text: &str) -> String {
    let __trace = stkcraft_trace::begin("report::svg_text", || stkcraft_trace::json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;"))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"output_bytes":value.len(),"content_redacted":true})
    });
    __result
}

pub fn chart_svg(report: &Report, width: u32, height: u32) -> String {
    stkcraft_trace::function(
        "report::chart_svg",
        || stkcraft_trace::json!({"width":width,"height":height,"rows":report.rows.len()}),
        || {
            let width = width.clamp(1, MAX_CHART_PIXELS);
            let height = height.clamp(1, MAX_CHART_PIXELS);
            let (left, top, right, bottom) = plot_rect(width, height);
            let mut svg = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><rect width=\"100%\" height=\"100%\" fill=\"#060a10\"/>"
            );
            svg.push_str(&format!(
                "<text x=\"12\" y=\"18\" fill=\"#cfe6ff\" font-family=\"sans-serif\" font-size=\"12\">{}</text>",
                svg_text(&report.title)
            ));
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
        },
        |value| stkcraft_trace::json!({"output_bytes":value.len(),"content_redacted":true}),
    )
}

fn draw_svg_axes(svg: &mut String, left: f64, top: f64, right: f64, bottom: f64, x_min: f64, x_max: f64) {
    let __trace = stkcraft_trace::begin(
        "report::draw_svg_axes",
        || stkcraft_trace::json!({"svg_bytes":svg.len(),"left":left,"top":top,"right":right,"bottom":bottom,"x_min":x_min,"x_max":x_max}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"svg_bytes":svg.len()})
    });
    __result
}

fn draw_line(image: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba<u8>) {
    let __trace = stkcraft_trace::begin(
        "report::draw_line",
        || stkcraft_trace::json!({"image_width":image.width(),"image_height":image.height(),"start":[x0,y0],"end":[x1,y1],"rgba":color.0}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"image_width":image.width(),"image_height":image.height()})
    });
    __result
}

fn draw_rect(image: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba<u8>) {
    let __trace = stkcraft_trace::begin(
        "report::draw_rect",
        || stkcraft_trace::json!({"image_width":image.width(),"image_height":image.height(),"start":[x0,y0],"end":[x1,y1],"rgba":color.0}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let width = image.width() as i32;
        let height = image.height() as i32;
        for y in y0.max(0)..y1.min(height) {
            for x in x0.max(0)..x1.min(width) {
                image.put_pixel(x as u32, y as u32, color);
            }
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"image_width":image.width(),"image_height":image.height()})
    });
    __result
}

fn draw_png_axes(image: &mut RgbaImage, width: u32, height: u32, x_min: f64, x_max: f64) {
    let __trace =
        stkcraft_trace::begin("report::draw_png_axes", || stkcraft_trace::json!({"width":width,"height":height,"x_min":x_min,"x_max":x_max}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"image_width":image.width(),"image_height":image.height()})
    });
    __result
}

pub fn chart_png(report: &Report, width: u32, height: u32) -> Result<Vec<u8>, ReportError> {
    stkcraft_trace::function(
        "report::chart_png",
        || stkcraft_trace::json!({"width":width,"height":height,"rows":report.rows.len()}),
        || {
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
        },
        |value| match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","output_bytes":v.len()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":e.diagnostic_kind()}),
        },
    )
}

pub fn chart_png_file(report: &Report, width: u32, height: u32, path: &std::path::Path) -> Result<(), ReportError> {
    stkcraft_trace::function(
        "report::chart_png_file",
        || stkcraft_trace::json!({"width":width,"height":height,"rows":report.rows.len(),"path_redacted":true}),
        || {
            let bytes = chart_png(report, width, height)?;
            std::fs::write(path, bytes).map_err(|error| ReportError::Render(error.to_string()))
        },
        |value| match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok"}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":e.diagnostic_kind()}),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_request(kind: ReportKind, target: &str) -> ReportRequest {
        let __trace = stkcraft_trace::begin("crates::report::src::lib::sample_request", || stkcraft_trace::json!({"target":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || ReportRequest { kind, target: target.to_string(), from_minutes: 0.0, to_minutes: 60.0 })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn orbit_report_has_numeric_rows() {
        let __trace = stkcraft_trace::begin("crates::report::src::lib::orbit_report_has_numeric_rows", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let name = scenario.object_names().first().cloned().unwrap_or_default();
            let report = generate(&scenario, &[], &sample_request(ReportKind::Orbit, &name)).unwrap();
            assert!(!report.rows.is_empty());
            assert_eq!(report.columns.len(), 7);
            assert!(to_csv(&report).contains("x_km"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn orbit_report_rejects_incompatible_or_non_finite_states() {
        let __trace =
            stkcraft_trace::begin("crates::report::src::lib::orbit_report_rejects_incompatible_or_non_finite_states", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn access_report_and_empty_error() {
        let __trace = stkcraft_trace::begin("crates::report::src::lib::access_report_and_empty_error", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let windows = vec![AccessWindow { start_minutes: 1.0, stop_minutes: 3.0 }, AccessWindow { start_minutes: 5.0, stop_minutes: 6.5 }];
            let request = sample_request(ReportKind::Access, "unused");
            let report = generate(&scenario, &windows, &request).unwrap();
            assert_eq!(report.rows.len(), 2);
            assert!(matches!(generate(&scenario, &[], &request), Err(ReportError::Empty)));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn object_report_and_unknown_target() {
        let __trace = stkcraft_trace::begin("crates::report::src::lib::object_report_and_unknown_target", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let report = generate(&scenario, &[], &sample_request(ReportKind::Object, "missing")).unwrap();
            assert!(!report.rows.is_empty());
            let bad = sample_request(ReportKind::Orbit, "missing");
            assert!(matches!(generate(&scenario, &[], &bad), Err(ReportError::UnknownTarget(_))));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn csv_escapes_and_txt_sanitizes() {
        let __trace = stkcraft_trace::begin("crates::report::src::lib::csv_escapes_and_txt_sanitizes", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn svg_and_png_charts_render() {
        let __trace = stkcraft_trace::begin("crates::report::src::lib::svg_and_png_charts_render", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn chart_row_limit_is_enforced() {
        let __trace = stkcraft_trace::begin("crates::report::src::lib::chart_row_limit_is_enforced", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let report =
                Report { title: "big".to_string(), columns: vec!["minutes".to_string()], rows: vec![vec!["0".to_string()]; MAX_REPORT_ROWS + 1] };
            assert!(matches!(chart_png(&report, 64, 64), Err(ReportError::TooManyRows)));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn access_chart_has_blocks() {
        let __trace = stkcraft_trace::begin("crates::report::src::lib::access_chart_has_blocks", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let windows = vec![AccessWindow { start_minutes: 0.0, stop_minutes: 10.0 }, AccessWindow { start_minutes: 20.0, stop_minutes: 30.0 }];
            let report = generate(&scenario, &windows, &sample_request(ReportKind::Access, "x")).unwrap();
            let svg = chart_svg(&report, 320, 200);
            assert!(svg.contains("<rect"));
            let png = chart_png(&report, 320, 200).unwrap();
            assert_eq!(png.get(..8), Some([137, 80, 78, 71, 13, 10, 26, 10].as_slice()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
