use super::*;

// Deliberately small synthetic registrations for hostile-response tests.
// Live controls exercise complete, independently pinned files.
const ID: &str = "control";
const PIN: &str = "1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef";

fn fixtures(product: Product) -> (Value, Value, Selection<'static>) {
    let wrap = |mut data: Value| {
        data["status"] = json!("ok");
        data["library_version"] = json!(VERSION);
        json!({"isError":false,"structuredContent":data})
    };
    let workflow = wrap(json!({"skill_name":"spacelibre-spaceenv","skill_markdown":"fixture"}));
    let mut caps = json!({"available_tools":[WORKFLOW,CAPABILITIES,FIELD_TOOL,SPECTRUM_TOOL],
        "coefficient_inputs":[],"radiation_inputs":[],"limits":{"spectrum_thresholds":MAX_ENERGIES}});
    let mut record = json!({"id":ID,"bytes":4096,"sha256":PIN,"model":product.label()});
    if product.tool() == FIELD_TOOL {
        let wmm = product == Product::Wmm2025;
        record["format"] = if wmm { json!("WmmCof") } else { json!("IgfrCof") };
        record["validity_decimal_year"] = if wmm { json!([2025., 2030.]) } else { json!([1900., 2030.]) };
        record["geodetic_height_range_km"] = if wmm { Value::Null } else { json!([-1., 600.]) };
        caps["coefficient_inputs"] = json!([record]);
    } else {
        record["energy_nodes_mev"] = json!([0.04, 1., 6.99984375]);
        caps["radiation_inputs"] = json!([record]);
    }
    (workflow, wrap(caps), Selection { product, id: ID, sha256: PIN })
}

fn dataset(product: Product) -> Dataset {
    let (w, c, s) = fixtures(product);
    Dataset::discover([1; 32], s, &w, &c).unwrap()
}

#[test]
fn rejects_ambiguous_id_digest_mismatch_wrong_model_and_malformed_domains() {
    let (w, c, s) = fixtures(Product::Ae8Max);
    let discover = |selection, caps: &Value| Dataset::discover([1; 32], selection, &w, caps);
    assert!(discover(s, &c).is_some());
    for (path, value) in [
        ("/radiation_inputs/0/sha256", json!("e".repeat(64))),
        ("/radiation_inputs/0/bytes", json!(134217729)),
        ("/radiation_inputs/0/model", json!("Ae8Min")),
        ("/radiation_inputs/0/energy_nodes_mev", json!([1., 1.])),
        ("/radiation_inputs/0/energy_nodes_mev", json!([1., 0.5])),
        ("/coefficient_inputs", json!([{"id":ID}])),
        ("/coefficient_inputs", json!([{"id":"../local"}])),
        ("/limits/spectrum_thresholds", json!(257)),
        ("/available_tools", json!([WORKFLOW, CAPABILITIES, FIELD_TOOL])),
        ("/library_version", json!("0.1.66")),
    ] {
        let mut bad = c.clone();
        *bad["structuredContent"].pointer_mut(path).unwrap() = value;
        assert!(discover(s, &bad).is_none(), "{path}");
    }
    let too_long = "a".repeat(65);
    for id in ["", "a/b", "a:b", &too_long] {
        let mut bad = c.clone();
        bad["structuredContent"]["radiation_inputs"][0]["id"] = json!(id);
        assert!(discover(Selection { id, ..s }, &bad).is_none());
    }
    assert!(discover(Selection { sha256: &"0".repeat(64), ..s }, &c).is_none());
    let (w, mut c, s) = fixtures(Product::Igrf);
    c["structuredContent"]["coefficient_inputs"][0]["geodetic_height_range_km"] = Value::Null;
    assert!(Dataset::discover([1; 32], s, &w, &c).is_none());
}

#[test]
fn magnetic_field_checks_input_echo_units_and_vector_identity() {
    let data = dataset(Product::Igrf);
    let field = |decimal_year, height_km| Input::Field { decimal_year, latitude_deg: 0., longitude_deg: 120., height_km };
    for bad in [field(2030.01, 0.), field(2025., 600.0001), field(2025., -1.01), field(f64::NAN, 100.)] {
        assert!(data.request(bad).is_none());
    }
    let wmm = dataset(Product::Wmm2025);
    assert!(wmm.request(field(2025., 850.)).is_some());
    assert!(wmm.request(field(2025., 851.)).is_none());
    assert!(wmm.request(field(2024., 0.)).is_none());
    let request = data.request(field(2025., 100.)).unwrap();
    let reply = json!({"structuredContent":{"status":"ok","library_version":VERSION,"input":data.registration(),
        "position":{"ellipsoid":"WGS84","height_km":100.,"latitude_deg":0.,"longitude_deg":120.},
        "frame":"geodetic NED","model_kind":"internal_only","decimal_year":2025.,
        "field_t":[3e-6,4e-6,0.],"field_nt":[3000.,4000.,0.],"total_t":5e-6}});
    let evaluated = EvaluatedFieldPoint { decimal_year: 2025., latitude_deg: 0., longitude_deg: 120., height_km: 100. };
    assert_eq!(request.model_output(&reply), Some(ModelOutput::InternalField { evaluated, ned_t: [3e-6, 4e-6, 0.], total_t: 5e-6 }));
    let adjacent = data.clone().with_field_echo(FieldEcho::AdjacentBinary64);
    let approved = adjacent.request(field(2025., 100.)).unwrap();
    let mut near = reply.clone();
    let next = f64::from_bits(100_f64.to_bits() + 1);
    near["structuredContent"]["position"]["height_km"] = json!(next);
    assert_eq!(
        approved.model_output(&near),
        Some(ModelOutput::InternalField { evaluated: EvaluatedFieldPoint { height_km: next, ..evaluated }, ned_t: [3e-6, 4e-6, 0.], total_t: 5e-6 })
    );
    near["structuredContent"]["position"]["height_km"] = json!(f64::from_bits(next.to_bits() + 1));
    assert!(approved.model_output(&near).is_none());
    near["structuredContent"]["position"]["height_km"] = json!(f64::from_bits(600_f64.to_bits() + 1));
    assert!(adjacent.request(field(2025., 600.)).unwrap().model_output(&near).is_none());
    let mut year = reply.clone();
    year["structuredContent"]["decimal_year"] = json!(f64::from_bits(2025_f64.to_bits() - 1));
    assert!(approved.model_output(&year).is_none());
    // Reproduced with the 0.1.65 stdio process at +5 TAI s from the
    // built-in TLE. Exact matching remains the default for every dataset.
    let asked = 2026.8525355286038;
    let returned = 2026.852535528604;
    year["structuredContent"]["decimal_year"] = json!(returned);
    assert!(data.request(field(asked, 100.)).unwrap().model_output(&year).is_none());
    assert!(matches!(adjacent.request(field(asked,100.)).unwrap().model_output(&year),
        Some(ModelOutput::InternalField{evaluated,..}) if evaluated.decimal_year==returned));
    assert!(wmm.request(field(2030., 0.)).is_none());
    for (path, value) in [
        ("/input/id", json!("different")),
        ("/input/sha256", json!("e".repeat(64))),
        ("/input/validity_decimal_year", json!([1900., 2031.])),
        ("/frame", json!("ECEF")),
        ("/position/ellipsoid", json!("sphere")),
        ("/position/height_km", json!(next)),
        ("/decimal_year", json!(2024.)),
        ("/model_kind", json!("external")),
        ("/field_nt/1", json!(4e-6)),
        ("/field_t", json!([0.])),
        ("/total_t", json!(1.)),
    ] {
        let mut bad = reply.clone();
        *bad["structuredContent"].pointer_mut(path).unwrap() = value;
        assert!(request.model_output(&bad).is_none(), "{path}");
    }
}

#[test]
fn native_coordinates_quantized_edges_and_stencil_are_not_clamped() {
    use SpectrumKind::*;
    for product in [Product::Ae8Max, Product::Ae8Min, Product::Ap8Max, Product::Ap8Min] {
        let dataset = dataset(product);
        let valid = |l, b, energies: &[f64], kind| {
            dataset.request(Input::Spectrum { native_l: l, native_b_over_b0: b, energies_mev: energies, kind }).is_some()
        };
        let (lo, hi) = if matches!(product, Product::Ae8Max | Product::Ae8Min) { (1.2_f64, 12_f64) } else { (1., 11.) };
        assert!(valid(lo, 1., &[0.04, 6.99984375], Integral));
        assert!(valid(hi, 1000., &[1.; MAX_ENERGIES], Differential));
        assert!(!valid(f64::from_bits(lo.to_bits() - 1), 1., &[1.], Integral));
        assert!(!valid(f64::from_bits(hi.to_bits() + 1), 1., &[1.], Integral));
        assert!(!valid(lo, 0.99, &[1.], Integral));
        assert!(!valid(lo, 1000.1, &[1.], Integral));
        assert!(!valid(lo, 1., &[7.], Integral));
        assert!(!valid(lo, 1., &[1.; MAX_ENERGIES + 1], Integral));
        for e in [&[][..], &[0.04], &[6.99984375], &[f64::NAN]] {
            assert!(!valid(lo, 1., e, Differential));
        }
    }
}

#[test]
fn unavailable_is_distinct_from_zero_out_of_order_and_malformed() {
    let data = dataset(Product::Ae8Max);
    let request = |kind| data.request(Input::Spectrum { native_l: 1.2, native_b_over_b0: 1., energies_mev: &[1., 4.], kind }).unwrap();
    let integral = request(SpectrumKind::Integral);
    let response = json!({"structuredContent":{"input":data.registration(),"status":"ok","library_version":VERSION,
        "energy_unit":"MeV","flux_unit":"m^-2 s^-1","quantity":"omnidirectional integral flux above threshold","native_l":1.2,"native_b_over_b0":1.,
        "values":[{"energy_mev":1.,"flux_m2_s":10000.,"log10_flux_cm2_s":0.,"status":"available"},
            {"energy_mev":4.,"flux_m2_s":null,"log10_flux_cm2_s":null,"status":"unavailable_or_below_resolution"}]}});
    assert_eq!(
        integral.model_output(&response),
        Some(ModelOutput::Spectrum {
            kind: SpectrumKind::Integral,
            points: vec![FluxPoint { energy_mev: 1., flux: Some(10000.) }, FluxPoint { energy_mev: 4., flux: None }]
        })
    );
    assert!(request(SpectrumKind::Differential).model_output(&response).is_none());
    for (path, value) in [
        ("/values/1/flux_m2_s", json!(0.)),
        ("/values/0/energy_mev", json!(4.)),
        ("/values/0/flux_m2_s", json!(-1.)),
        ("/values/0/log10_flux_cm2_s", json!(1.)),
        ("/energy_unit", json!("eV")),
        ("/flux_unit", json!("cm^-2 s^-1")),
        ("/native_l", json!(2.)),
        ("/native_b_over_b0", json!(2.)),
        ("/values", json!([])),
    ] {
        let mut bad = response.clone();
        *bad["structuredContent"].pointer_mut(path).unwrap() = value;
        assert!(integral.model_output(&bad).is_none(), "{path}");
    }
}
