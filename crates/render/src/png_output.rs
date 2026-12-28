//! A tEXt chunk travels with the image. No paths, names, tokens or source documents.
use std::io::{self, Write};
use std::path::Path;
use stkcraft_scenario::OrientationAt;

pub(super) fn save(image: &image::RgbaImage, path: &Path, orientation: Option<&OrientationAt>, create_new: bool) -> io::Result<()> {
    let result: io::Result<()> = (|| {
        let file = if create_new { std::fs::File::create_new(path)? } else { std::fs::File::create(path)? };
        let mut out = io::BufWriter::new(file);
        let mut encoder = png::Encoder::new(&mut out, image.width(), image.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        if let Some(o) = orientation {
            encoder.add_text_chunk("STKCraft.EOP".into(), o.record().to_string())?;
        }
        let mut writer = encoder.write_header()?;
        writer.write_image_data(image.as_raw())?;
        writer.finish()?;
        out.flush()
    })();
    stkcraft_trace::function_result("render::png_output::save", || {
        stkcraft_trace::json!({
            "input":{"width_px":image.width(),"height_px":image.height(),"epoch_tai":orientation.map(|o|o.epoch_tai),"create_new":create_new},
            "output":{"written":result.is_ok(),"eop_record":result.is_ok() && orientation.is_some()},"error":result.is_err()
        })
    });
    result
}
