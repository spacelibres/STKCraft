//! Independent implicit-surface check through the same API a downstream Rust client calls.
#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use stkcraft_engine::Engine;

#[test]
fn sites_follow_the_surface_normal_in_the_declared_axes() {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let mut count = 0;
    let mut max_surface = 0_f64;
    let mut max_direction = 0_f64;
    // Axes themselves are checked against PCK and WGS84 in stkcraft-ephem.
    // Here subtract the given height, then test the implicit equation and
    // its gradient. Neither operation invokes the forward or inverse solver.
    for body in ["mercury", "venus", "earth", "moon", "mars", "jupiter", "saturn", "uranus", "neptune"] {
        for (lat, lon, h) in [(-90_f64, -180_f64, 0.), (-47., 125., -1.), (0., 90., 0.5), (35., -115., 100_000.), (90., 180., 10.)] {
            count += 1;
            let name = format!("Site{count}");
            engine.execute("object.create.facility", &json!({"name":name,"body":body,"lat":lat,"lon":lon,"height":h})).unwrap();
            let mut first = None;
            for minutes in [-5., 120.] {
                let result = engine.execute("object.state", &json!({"name":name,"frame":"bodyfixed","minutes":minutes})).unwrap();
                assert_eq!(result["body"], body);
                assert_eq!(result["unit"], "km");
                let [x, y, z] = ["x", "y", "z"].map(|axis| result[axis].as_f64().unwrap());
                assert_eq!(["vx", "vy", "vz"].map(|axis| result[axis].as_f64().unwrap()), [0.; 3]);
                if let Some(before) = first.replace([x, y, z]) {
                    assert_eq!(before, [x, y, z]);
                }
                let reference = &result["stateContext"]["sources"][0]["surfaceReference"];
                let a = reference["equatorialRadiusKm"].as_f64().unwrap();
                let b = reference["polarRadiusKm"].as_f64().unwrap();
                assert!(a >= b && b > 0.);
                let (s, c) = lat.to_radians().sin_cos();
                let (v, u) = lon.to_radians().sin_cos();
                let (x, y, z) = (x - h * c * u, y - h * c * v, z - h * s);
                let residual = ((x / a).hypot(y / a).hypot(z / b) - 1.).abs();
                let (gx, gy, gz) = (x / (a * a), y / (a * a), z / (b * b));
                let norm = gx.hypot(gy).hypot(gz);
                let mismatch = (gx / norm - c * u).hypot(gy / norm - c * v).hypot(gz / norm - s);
                assert!(residual < 5e-14 && mismatch < 5e-14, "{body}: {residual:e}, {mismatch:e}");
                max_surface = max_surface.max(residual);
                max_direction = max_direction.max(mismatch);
            }
        }
    }
    eprintln!("{count} synthetic sites at two epochs, max normalized radius residual {max_surface:e}, max unit normal mismatch {max_direction:e}");
}
