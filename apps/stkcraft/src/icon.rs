//! Product icon drawn in code (no external asset).

pub fn icon() -> egui::IconData {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let put = |rgba: &mut Vec<u8>, x: i32, y: i32, color: [u8; 4]| {
        if x < 0 || y < 0 {
            return;
        }
        let (x, y) = (x as u32, y as u32);
        if x >= size || y >= size {
            return;
        }
        let index = ((y * size + x) * 4) as usize;
        if index + 3 < rgba.len() {
            rgba[index..index + 4].copy_from_slice(&color);
        }
    };
    for y in 0..size as i32 {
        for x in 0..size as i32 {
            put(&mut rgba, x, y, [10, 16, 24, 255]);
        }
    }
    for y in 0..size as i32 {
        for x in 0..size as i32 {
            let dx = x as f32 - 32.0;
            let dy = y as f32 - 32.0;
            let radius = (dx * dx + dy * dy).sqrt();
            if radius < 9.0 {
                put(&mut rgba, x, y, [222, 232, 240, 255]);
            }
            let ellipse = (dx / 26.0).powi(2) + (dy / 10.0).powi(2);
            if (ellipse - 1.0).abs() < 0.08 {
                put(&mut rgba, x, y, [45, 189, 200, 255]);
            }
        }
    }
    put(&mut rgba, 52, 24, [235, 178, 74, 255]);
    put(&mut rgba, 53, 24, [235, 178, 74, 255]);
    egui::IconData { rgba, width: size, height: size }
}
