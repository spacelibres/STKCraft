/// Synthetic binary PCK (DAF, one type 2 segment for frame 31008 relative to frame 1).
pub fn binary_pck(angle: f64) -> Vec<u8> {
    const RECORD: usize = 1024;
    fn i32_at(bytes: &mut [u8], offset: usize, value: i32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn f64_at(bytes: &mut [u8], offset: usize, value: f64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
    let data = [0.0, 1000.0, angle, 0.0, 0.0, -1000.0, 2000.0, 5.0, 1.0];
    let data_offset = 3 * RECORD;
    let begin = (data_offset / 8 + 1) as i32;
    let end = begin + data.len() as i32 - 1;
    let length = (data_offset + data.len() * 8).div_ceil(RECORD) * RECORD;
    let mut bytes = vec![0u8; length];
    bytes[..8].copy_from_slice(b"DAF/PCK ");
    i32_at(&mut bytes, 8, 2);
    i32_at(&mut bytes, 12, 5);
    i32_at(&mut bytes, 76, 2);
    i32_at(&mut bytes, 80, 2);
    bytes[88..96].copy_from_slice(b"LTL-IEEE");
    let summary = RECORD;
    f64_at(&mut bytes, summary, 0.0);
    f64_at(&mut bytes, summary + 8, 0.0);
    f64_at(&mut bytes, summary + 16, 1.0);
    f64_at(&mut bytes, summary + 24, -1000.0);
    f64_at(&mut bytes, summary + 32, 1000.0);
    for (index, value) in [31008, 1, 2].into_iter().enumerate() {
        i32_at(&mut bytes, summary + 40 + index * 4, value);
    }
    i32_at(&mut bytes, summary + 52, begin);
    i32_at(&mut bytes, summary + 56, end);
    for (index, value) in data.into_iter().enumerate() {
        f64_at(&mut bytes, data_offset + index * 8, value);
    }
    bytes
}
