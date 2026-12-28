//! Native chart marks. Labels come only from fixed ASCII tokens, validated
//! hexadecimal digests and numeric values. Never insert user names or paths.
use super::*;
use std::fmt::Write;
use stkcraft_trace::{function_result, json};

pub(super) type Point = (f64, f64);
pub(super) type Ink = [u8; 3];
pub(super) const BACK: Ink = [252, 253, 254];
pub(super) const INK: Ink = [18, 42, 68];
pub(super) const GRID: Ink = [201, 208, 216];
pub(super) const BLUE: Ink = [0, 108, 224];
pub(super) const GREEN: Ink = [23, 110, 85];
pub(super) const AMBER: Ink = [132, 90, 11];

pub(super) enum Mark {
    Label(Point, String, Ink),
    Line(Point, Point, Ink),
    Dot(Point, Ink),
    Interval { at: Point, size: Point, gap: bool, ink: Ink },
}

pub(super) fn render(marks: Vec<Mark>, width: u32, height: u32, svg: bool) -> Result<Vec<u8>, ReportError> {
    let count = marks.len();
    let result = (|| {
        if svg {
            let mut text = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="monospace" font-size="13"><rect width="100%" height="100%" fill="rgb(252,253,254)"/>"#
            );
            let rgb = |[r, g, b]: Ink| format!("rgb({r},{g},{b})");
            for mark in marks {
                let _ = match mark {
                    Mark::Label((x, y), s, c) => writeln!(text, r#"<text x="{x}" y="{}" fill="{}">{s}</text>"#, y + 11., rgb(c)),
                    Mark::Line((a, b), (x, y), c) => writeln!(
                        text,
                        r#"<line x1="{a}" y1="{b}" x2="{x}" y2="{y}" stroke="{}" stroke-width="{}"/>"#,
                        rgb(c),
                        if c == GRID { 1.0 } else { 1.6 }
                    ),
                    Mark::Interval { at: (x, y), size: (w, h), gap, ink } => writeln!(
                        text,
                        r#"<rect data-lane="{}" x="{x}" y="{y}" width="{w}" height="{h}" fill="{}"/>"#,
                        if gap { "gap" } else { "access" },
                        rgb(ink)
                    ),
                    Mark::Dot((x, y), c) => writeln!(text, r#"<circle cx="{x}" cy="{y}" r="2" fill="{}"/>"#, rgb(c)),
                };
            }
            text.push_str("</svg>");
            Ok(text.into_bytes())
        } else {
            let rgba = |[r, g, b]: Ink| Rgba([r, g, b, 255]);
            let mut image = RgbaImage::from_pixel(width, height, rgba(BACK));
            let px = |v: f64| v.round() as i32;
            for mark in marks {
                match mark {
                    Mark::Label((x, y), s, c) => caption(&mut image, px(x), px(y), &s, rgba(c)),
                    Mark::Line((a, b), (x, y), c) => draw_line(&mut image, px(a), px(b), px(x), px(y), rgba(c)),
                    Mark::Interval { at: (x, y), size: (w, h), ink, .. } => {
                        // A raster cannot show a fraction of a pixel. Cover the occupied
                        // pixel even for subpixel spans. SVG and data keep the true width.
                        draw_rect(&mut image, x.floor() as i32, px(y), (x + w).ceil() as i32, px(y + h), rgba(ink));
                    }
                    Mark::Dot((x, y), c) => draw_rect(&mut image, px(x) - 1, px(y) - 1, px(x) + 2, px(y) + 2, rgba(c)),
                }
            }
            let mut bytes = Vec::new();
            DynamicImage::ImageRgba8(image)
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
                .map_err(|e| ReportError::Render(e.to_string()))?;
            Ok(bytes)
        }
    })();
    function_result(
        "report::plot::render",
        || json!({"input":{"marks":count,"width_px":width,"height_px":height,"svg":svg},"output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(error_class)}),
    );
    result
}
// Built-in 3 by 5 strokes for the chart's fixed alphabet and numbers.
fn caption(img: &mut RgbaImage, x: i32, y: i32, text: &str, ink: Rgba<u8>) {
    let mut count = 0;
    for (i, ch) in text.bytes().take(80).enumerate() {
        let bits: u32 = match ch {
            b'0' => 0x75557,
            b'1' => 0x26227,
            b'2' => 0x71747,
            b'3' => 0x71717,
            b'4' => 0x55711,
            b'5' => 0x74717,
            b'6' => 0x74757,
            b'7' => 0x71122,
            b'8' => 0x75757,
            b'9' => 0x75717,
            b'A' => 0x25755,
            b'B' => 0x65656,
            b'C' => 0x34443,
            b'D' => 0x65556,
            b'E' => 0x74647,
            b'F' => 0x74644,
            b'G' => 0x34553,
            b'H' => 0x55755,
            b'I' => 0x72227,
            b'K' => 0x55655,
            b'L' => 0x44447,
            b'M' => 0x57755,
            b'N' => 0x57775,
            b'O' => 0x25552,
            b'P' => 0x65644,
            b'R' => 0x65655,
            b'S' => 0x34216,
            b'T' => 0x72222,
            b'U' => 0x55557,
            b'V' => 0x55552,
            b'W' => 0x55775,
            b'X' => 0x55255,
            b'Y' => 0x55222,
            b'/' => 0x11244,
            b'Z' => 0x71247,
            b'.' => 0x00002,
            b'-' => 0x00700,
            b'+' => 0x02720,
            _ => 0,
        };
        for row in 0..5 {
            for col in 0..3 {
                if bits & (1 << ((4 - row) * 4 + 2 - col)) != 0 {
                    let (a, b) = (x + i as i32 * 8 + col * 2, y + row * 2);
                    draw_rect(img, a, b, a + 2, b + 2, ink);
                }
            }
        }
        count += 1;
    }
    function_result("report::plot::caption", || json!({"input":{"origin_px":[x,y],"bytes":text.len()},"output":{"characters":count}}));
}
