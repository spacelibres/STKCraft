use super::*;

fn envelope(data: Value) -> Value {
    json!({"structuredContent":data,"isError":false})
}

fn discovery() -> (Value, Value) {
    (
        envelope(json!({"status":"ok","library_version":VERSION,"skill_name":"spacelibre-spaceenv","skill_markdown":"test"})),
        envelope(json!({"status":"ok","library_version":VERSION,"available_tools":[WORKFLOW,CAPABILITIES,NRL_TOOL,US_TOOL]})),
    )
}

fn control(activity: Activity) -> Input {
    Input::Nrlmsise00 {
        day_of_year: 172,
        utc_seconds: 29000.,
        latitude_rad: 60_f64.to_radians(),
        longitude_rad: (-70_f64).to_radians(),
        altitude_m: 400000.,
        activity,
    }
}

#[test]
fn discovery_requires_actual_session_metadata_and_both_tools() {
    let (workflow, caps) = discovery();
    for model in [Model::Nrlmsise00, Model::Us1976] {
        assert!(SpaceEnv::discover(model, [0; 32], &workflow, &caps).is_none());
        assert!(SpaceEnv::discover(model, [1; 32], &workflow, &caps).is_some());
        for pointer in ["/isError", "/structuredContent/status", "/structuredContent/library_version", "/structuredContent/available_tools"] {
            let mut bad = caps.clone();
            *bad.pointer_mut(pointer).unwrap() = Value::Null;
            assert!(SpaceEnv::discover(model, [1; 32], &workflow, &bad).is_none());
        }
        let mut duplicate = caps.clone();
        duplicate["structuredContent"]["available_tools"].as_array_mut().unwrap().push(json!(model.tool()));
        assert!(SpaceEnv::discover(model, [1; 32], &workflow, &duplicate).is_none());
        assert!(SpaceEnv::discover(model, [1; 32], &caps, &workflow).is_none());
        assert!(SpaceEnv::discover(model, [1; 32], &Value::Null, &caps).is_none());
    }
}

#[test]
fn recorded_spaceenv_control_uses_effective_density_only_for_drag() {
    // Response fields observed via SpaceEnv 0.1.65 for the stated synthetic
    // drivers. Protocol fixture, not an independent measurement of the atmosphere.
    let (workflow, caps) = discovery();
    let service = SpaceEnv::discover(Model::Nrlmsise00, [1; 32], &workflow, &caps).unwrap();
    let activity = Activity { daily_f107_sfu: 150., mean81_f107_sfu: 150., ap: Ap::Daily(4.), local_apparent_solar_time_hours: 16. };
    let req = service.request(control(activity)).unwrap();
    let reply = envelope(json!({"status":"ok","library_version":"0.1.65","model":"NRLMSISE00",
        "density_kg_m3":4.074713532757222e-12_f64,"effective_density_kg_m3":4.075421960521622e-12_f64,
        "explicit_input":{"day_of_year":172,"utc_seconds":29000.0,"latitude_rad":1.0471975511965976_f64,
          "longitude_rad":-1.2217304763960306_f64,"altitude_m":400000.0,"ap":{"mode":"daily","value":4.0},
          "daily_f107_sfu":150.0,"mean81_f107_sfu":150.0,"local_apparent_solar_time_hours":16.0}}));
    assert_eq!(req.tool(), NRL_TOOL);
    assert_eq!(req.arguments(), &reply["structuredContent"]["explicit_input"]);
    assert_eq!(req.density_kg_m3(&reply), Some(4.075421960521622e-12));
    for (pointer, bad) in [
        ("/isError", json!(true)),
        ("/structuredContent/model", json!("US1976_subset")),
        ("/structuredContent/library_version", json!("0.1.66")),
        ("/structuredContent/explicit_input/altitude_m", json!(400001.)),
        ("/structuredContent/explicit_input/ap/value", json!(3.)),
        ("/structuredContent/status", json!("error")),
        ("/structuredContent/density_kg_m3", json!(-1.)),
        ("/structuredContent/effective_density_kg_m3", Value::Null),
        ("/structuredContent/effective_density_kg_m3", json!(1e-13)),
    ] {
        let mut wrong = reply.clone();
        *wrong.pointer_mut(pointer).unwrap() = bad;
        assert!(req.density_kg_m3(&wrong).is_none(), "{pointer}");
    }
    for invalid in [
        Activity { ap: Ap::Daily(f64::NAN), ..activity },
        Activity { ap: Ap::History([-1.; 7]), ..activity },
        Activity { daily_f107_sfu: 0., ..activity },
        Activity { mean81_f107_sfu: f64::INFINITY, ..activity },
        Activity { local_apparent_solar_time_hours: 24., ..activity },
    ] {
        assert!(service.request(control(invalid)).is_none());
    }
    let history = service.request(control(Activity { ap: Ap::History([4.; 7]), ..activity })).unwrap();
    assert_eq!(history.arguments()["ap"], json!({"mode":"history","value":[4.,4.,4.,4.,4.,4.,4.]}));
    assert!(history.density_kg_m3(&reply).is_none());
    assert!(service.request(Input::Us1976 { geometric_altitude_m: 0. }).is_none());
}

#[test]
fn us1976_has_separate_geometric_domain_and_reply() {
    let (workflow, caps) = discovery();
    let service = SpaceEnv::discover(Model::Us1976, [1; 32], &workflow, &caps).unwrap();
    let sample = |geometric_altitude_m| service.request(Input::Us1976 { geometric_altitude_m });
    let req = sample(0.).unwrap();
    let reply = envelope(json!({"status":"ok","library_version":"0.1.65","model":"US1976_subset","altitude_m":0.,
        "density_kg_m3":1.2249991558877122_f64}));
    assert_eq!(req.arguments(), &json!({"altitude_m":0.}));
    assert_eq!(req.density_kg_m3(&reply), Some(1.2249991558877122));
    assert!(sample(70000.).unwrap().density_kg_m3(&reply).is_none());
    for altitude in [70000.01, -0.01, f64::INFINITY, f64::NAN] {
        assert!(sample(altitude).is_none());
    }
}
