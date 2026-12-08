use magnus::{Error, RArray, RHash, function};
use ballistics_engine::{
    AtmosphericConditions, BCSegmentData, BallisticInputs, DragModel, MonteCarloParams,
    StationAtmospherePresence, TrajectorySolver, WindConditions,
    calculate_zero_angle_with_station_presence, run_monte_carlo,
};
use ballistics_engine::wind::WindSegment;

// Unit conversion constants
const GRAINS_TO_KG: f64 = 0.00006479891;
const FPS_TO_MPS: f64 = 0.3048;
const YARDS_TO_METERS: f64 = 0.9144;
const INCHES_TO_METERS: f64 = 0.0254;
const MPH_TO_MPS: f64 = 0.44704;
const MPH_TO_KMH: f64 = 1.609344;
const INHG_TO_HPA: f64 = 33.8639;
const DEGREES_TO_RADIANS: f64 = std::f64::consts::PI / 180.0;
const JOULES_TO_FTLBS: f64 = 0.737562;
const METERS_TO_INCHES: f64 = 39.37007874;

// Defaults taken from the CLI, so that a key left out flies what the CLI flies when the same
// flag is left out.
/// `drag_model` left out: the CLI's `--drag-model` default.
const DEFAULT_DRAG_MODEL: &str = "G1";
/// `max_range_yards` left out: the CLI's `trajectory --max-range` default, 1000 yd.
const DEFAULT_MAX_RANGE_YARDS: f64 = 1000.0;
/// `powder_temp_sensitivity` left out: the CLI's 1 fps per degree F, in this key's unit, m/s
/// per degree C (0.54864).
const DEFAULT_POWDER_SENSITIVITY_MPS_PER_C: f64 = FPS_TO_MPS * 9.0 / 5.0;
/// `powder_temp_f` left out: the CLI's linear-model reference temperature, 70 F.
const DEFAULT_POWDER_TEMP_F: f64 = 70.0;
/// An `atmosphere` temperature or pressure left out: the CLI's imperial 59 F and 29.92 inHg.
const DEFAULT_TEMPERATURE_F: f64 = 59.0;
const DEFAULT_PRESSURE_INHG: f64 = 29.92;
/// `monte_carlo` geometry left out: the CLI's `monte-carlo` bore 1.5 m above the ground, with
/// the ground at 0, so a trial that falls to the ground ends there.
const MONTE_CARLO_BORE_HEIGHT_M: f64 = 1.5;
const MONTE_CARLO_GROUND_M: f64 = 0.0;

// Typed wrappers around RHash::lookup2 — magnus's lookup2<T,U,V> can't infer the output
// type V from the default U, so give each call site a concrete return type here.
fn opt_f64(h: &RHash, key: &str, default: f64) -> Result<f64, Error> {
    h.lookup2(key, default)
}
fn opt_bool(h: &RHash, key: &str, default: bool) -> Result<bool, Error> {
    h.lookup2(key, default)
}
fn opt_str(h: &RHash, key: &str, default: &str) -> Result<String, Error> {
    h.lookup2(key, default.to_string())
}
fn opt_usize(h: &RHash, key: &str, default: usize) -> Result<usize, Error> {
    h.lookup2(key, default)
}

/// Read `drag_model` with the engine's own parser: G1, G2, G5, G6, G7, G8, GI, GS or RA4, in
/// any letter case, as the CLI's `--drag-model`. Anything else raises ArgumentError worded like
/// the CLI's refusal. (Before 0.52.0 only G1, G7 and G8 were read; the other six raised.)
fn drag_from_str(ruby: &magnus::Ruby, s: &str) -> Result<DragModel, Error> {
    DragModel::from_str(s).ok_or_else(|| {
        Error::new(
            ruby.exception_arg_error(),
            format!(
                "invalid value '{s}' for 'drag_model' \
                 [possible values: g1, g2, g5, g6, g7, g8, gi, gs, ra4]"
            ),
        )
    })
}

/// Build WindConditions from an optional `wind` sub-hash (mph & degrees -> m/s & radians).
fn build_wind(h: &RHash) -> Result<WindConditions, Error> {
    if let Some(w) = h.lookup::<_, Option<RHash>>("wind")? {
        Ok(WindConditions {
            speed: opt_f64(&w, "speed_mph", 0.0)? * MPH_TO_MPS,
            direction: opt_f64(&w, "direction_degrees", 0.0)? * DEGREES_TO_RADIANS,
            // ballistics-engine 0.24.0 added vertical_speed (MBA-728); the Ruby `wind`
            // sub-hash has no vertical-wind key yet, so leave it at the engine default (0.0).
            ..Default::default()
        })
    } else {
        Ok(WindConditions::default())
    }
}

/// Build AtmosphericConditions from an optional `atmosphere` sub-hash, with which of its
/// temperature and pressure are readings. Note: AtmosphericConditions.humidity is PERCENT
/// (0-100), pressure is hPa, temp is Celsius.
///
/// A `temperature_f` or `pressure_inhg` key that is present (and not nil) is a reading and
/// flies exactly as given, whatever its value and whatever the altitude. A key left out takes
/// the 59 °F / 29.92 inHg default, as the CLI's imperial `--temperature` / `--pressure` left
/// out, and keeps the engine's legacy rule: above 1 m of altitude the default becomes the
/// ICAO standard air there, as an omitted value always has. No `atmosphere` hash is the same
/// as an empty one: nothing is a reading, at sea level, 59 °F and 29.92 inHg (1013.21 hPa),
/// 50 % humidity. (Before 0.52.0 no hash flew 1013.25 hPa, which the CLI's imperial default
/// is not.)
fn build_atmosphere(
    h: &RHash,
) -> Result<(AtmosphericConditions, StationAtmospherePresence), Error> {
    let a = h.lookup::<_, Option<RHash>>("atmosphere")?;
    let read = |key: &str| -> Result<Option<f64>, Error> {
        match &a {
            Some(a) => a.lookup::<_, Option<f64>>(key),
            None => Ok(None),
        }
    };
    let temp_f = read("temperature_f")?;
    let pressure_inhg = read("pressure_inhg")?;
    let presence = StationAtmospherePresence::new(temp_f.is_some(), pressure_inhg.is_some());
    let temp_f = temp_f.unwrap_or(DEFAULT_TEMPERATURE_F);
    let pressure_inhg = pressure_inhg.unwrap_or(DEFAULT_PRESSURE_INHG);
    Ok((
        AtmosphericConditions {
            temperature: (temp_f - 32.0) * 5.0 / 9.0,
            pressure: pressure_inhg * INHG_TO_HPA,
            humidity: read("humidity_percent")?.unwrap_or(50.0),
            altitude: read("altitude_feet")?.unwrap_or(0.0) * FPS_TO_MPS,
        },
        presence,
    ))
}

/// Copy the shot's air onto the inputs, as the CLI does. The engine resolves the powder
/// model's muzzle velocity from `inputs.temperature`, not from the atmosphere it flies, so
/// without this a `temperature_f` never reached the powder model: it always read 59 °F.
fn fly_in_air(inputs: &mut BallisticInputs, atmosphere: &AtmosphericConditions) {
    inputs.temperature = atmosphere.temperature;
    inputs.pressure = atmosphere.pressure;
    inputs.humidity_percent = atmosphere.humidity;
    inputs.altitude = atmosphere.altitude;
}

/// `bc_segments` = array of [mach, bc] pairs (Mach-keyed). Converts directly.
fn extract_bc_segments(h: &RHash) -> Result<Option<Vec<(f64, f64)>>, Error> {
    match h.lookup::<_, Option<Vec<(f64, f64)>>>("bc_segments")? {
        Some(v) if !v.is_empty() => Ok(Some(v)),
        _ => Ok(None),
    }
}

/// `bc_segments_data` = array of {velocity_min_fps, velocity_max_fps, bc} hashes
/// OR [vmin_fps, vmax_fps, bc] triples. Velocities stay in FPS: the solver compares
/// BCSegmentData bounds directly against the bullet's velocity_fps (not m/s).
/// RHash is not TryConvertOwned, so iterate by index and try the hash form first.
///
/// A hash entry must carry its BC as `bc` (or `bc_value`); one without either raises
/// ArgumentError. It used to fly a BC of 0, a bullet that stops within a few inches.
fn extract_bc_segments_data(
    ruby: &magnus::Ruby,
    h: &RHash,
) -> Result<Vec<BCSegmentData>, Error> {
    let mut out = Vec::new();
    if let Some(arr) = h.lookup::<_, Option<RArray>>("bc_segments_data")? {
        for i in 0..arr.len() {
            if let Ok(seg) = arr.entry::<RHash>(i as isize) {
                let bc = match seg.lookup::<_, Option<f64>>("bc")? {
                    Some(v) => v,
                    None => seg.lookup::<_, Option<f64>>("bc_value")?.ok_or_else(|| {
                        Error::new(
                            ruby.exception_arg_error(),
                            format!(
                                "bc_segments_data entry {i} has no \"bc\" (or \"bc_value\")"
                            ),
                        )
                    })?,
                };
                out.push(BCSegmentData {
                    velocity_min: seg.fetch::<_, f64>("velocity_min_fps")?,
                    velocity_max: seg.fetch::<_, f64>("velocity_max_fps")?,
                    bc_value: bc,
                });
            } else {
                let (vmin, vmax, bc): (f64, f64, f64) = arr.entry(i as isize)?;
                out.push(BCSegmentData {
                    velocity_min: vmin,
                    velocity_max: vmax,
                    bc_value: bc,
                });
            }
        }
    }
    Ok(out)
}

/// `wind_segments` = array of [speed_mph, angle_degrees, until_yards] -> engine
/// `WindSegment` (km/h, deg, meters). ballistics-engine 0.24.0 converted `WindSock` /
/// `TrajectorySolver::set_wind_segments` from `(f64, f64, f64)` tuples to this named
/// struct; keep the Ruby-facing arrays as plain 3-number triples and convert at the
/// boundary via `WindSegment::new`.
fn extract_wind_segments(h: &RHash) -> Result<Vec<WindSegment>, Error> {
    match h.lookup::<_, Option<Vec<(f64, f64, f64)>>>("wind_segments")? {
        Some(v) => Ok(v
            .into_iter()
            .map(|(mph, ang, until_yd)| {
                WindSegment::new(mph * MPH_TO_KMH, ang, until_yd * YARDS_TO_METERS)
            })
            .collect()),
        None => Ok(Vec::new()),
    }
}

/// `powder_temp_curve` = array of [temp_f, velocity_fps] -> [(celsius, m/s)].
fn extract_powder_curve(h: &RHash) -> Result<Option<Vec<(f64, f64)>>, Error> {
    match h.lookup::<_, Option<Vec<(f64, f64)>>>("powder_temp_curve")? {
        Some(v) if !v.is_empty() => Ok(Some(
            v.into_iter()
                .map(|(tf, vfps)| ((tf - 32.0) * 5.0 / 9.0, vfps * FPS_TO_MPS))
                .collect(),
        )),
        _ => Ok(None),
    }
}

/// The model `enable_wind_shear` turns on when the hash names none: the CLI's default
/// `--wind-shear-model` and the profile the C ABI names, since neither lets a caller ask for
/// shear without getting one.
const DEFAULT_WIND_SHEAR_MODEL: &str = "power_law";

/// Resolve `wind_shear_model`. A model the hash names, `"none"` included, is kept exactly as
/// given. When the key is absent (or nil) the default follows the flag: `"power_law"` when
/// `enable_wind_shear` is set, `"none"` when it is not.
///
/// The omitted model used to default to `"none"` whatever the flag said. `TrajectorySolver`,
/// which every hash entry point here reaches, read that as the power law until engine
/// 0.49.0; from 0.49.0 it reads `"none"` as no shear, so without this default a hash that
/// only set the flag would silently lose the shear it has always had.
fn resolve_wind_shear_model(h: &RHash, enable_wind_shear: bool) -> Result<String, Error> {
    Ok(match h.lookup::<_, Option<String>>("wind_shear_model")? {
        Some(model) => model,
        None if enable_wind_shear => DEFAULT_WIND_SHEAR_MODEL.to_string(),
        None => "none".to_string(),
    })
}

/// Build a fully-populated BallisticInputs from an imperial Ruby hash (imperial -> SI).
/// Shared by solve, calculate_zero_angle, and monte_carlo.
fn build_inputs(ruby: &magnus::Ruby, h: &RHash) -> Result<BallisticInputs, Error> {
    let drag_model = drag_from_str(ruby, &opt_str(h, "drag_model", DEFAULT_DRAG_MODEL)?)?;
    let bullet_diameter_inches: f64 = h.fetch("bullet_diameter_inches")?;
    let bullet_weight_grains: f64 = h.fetch("bullet_weight_grains")?;
    let muzzle_velocity_fps: f64 = h.fetch("muzzle_velocity_fps")?;
    // Twist left out: the CLI's default, the Miller twist that gives this bullet a stability
    // of 2.0 (from its diameter, weight and muzzle velocity), not a fixed 1:10.
    let twist_rate = match h.lookup::<_, Option<f64>>("twist_rate_inches")? {
        Some(t) => t,
        None => ballistics_engine::stability::default_twist_inches(
            bullet_diameter_inches * INCHES_TO_METERS,
            bullet_weight_grains * GRAINS_TO_KG,
            muzzle_velocity_fps * FPS_TO_MPS,
        ),
    };

    let bc_seg_data = extract_bc_segments_data(ruby, h)?;
    let enable_wind_shear = opt_bool(h, "enable_wind_shear", false)?;
    let wind_shear_model = resolve_wind_shear_model(h, enable_wind_shear)?;

    let mut inputs = BallisticInputs {
        bc_type: drag_model,
        bc_value: h.fetch("bc")?,
        bullet_diameter: bullet_diameter_inches * INCHES_TO_METERS,
        bullet_mass: bullet_weight_grains * GRAINS_TO_KG,
        bullet_length: h.fetch::<_, f64>("bullet_length_inches")? * INCHES_TO_METERS,
        muzzle_velocity: muzzle_velocity_fps * FPS_TO_MPS,
        sight_height: h.fetch::<_, f64>("sight_height_inches")? * INCHES_TO_METERS,
        target_distance: h.fetch::<_, f64>("zero_distance_yards")? * YARDS_TO_METERS,
        // geometry / aim
        shooting_angle: opt_f64(h, "shooting_angle_degrees", 0.0)? * DEGREES_TO_RADIANS,
        muzzle_angle: opt_f64(h, "muzzle_angle_degrees", 0.0)? * DEGREES_TO_RADIANS,
        azimuth_angle: opt_f64(h, "azimuth_angle_degrees", 0.0)? * DEGREES_TO_RADIANS,
        twist_rate, // inches/turn, NOT SI
        is_twist_right: opt_bool(h, "is_right_twist", true)?,
        caliber_inches: bullet_diameter_inches,
        weight_grains: bullet_weight_grains,
        muzzle_height: opt_f64(h, "muzzle_height_inches", 0.0)? * INCHES_TO_METERS,
        target_height: opt_f64(h, "target_height_inches", 0.0)? * INCHES_TO_METERS,
        // physics flags
        enable_aerodynamic_jump: opt_bool(h, "enable_aerodynamic_jump", false)?,
        enable_advanced_effects: opt_bool(h, "enable_advanced_effects", false)?,
        enable_magnus: opt_bool(h, "enable_magnus", false)?,
        enable_coriolis: opt_bool(h, "enable_coriolis", false)?,
        latitude: h.lookup::<_, Option<f64>>("latitude_degrees")?,
        shot_azimuth: opt_f64(h, "shot_direction_degrees", 0.0)? * DEGREES_TO_RADIANS,
        use_enhanced_spin_drift: opt_bool(h, "use_enhanced_spin_drift", false)?,
        use_form_factor: opt_bool(h, "use_form_factor", false)?,
        use_cluster_bc: opt_bool(h, "use_cluster_bc", false)?,
        enable_pitch_damping: opt_bool(h, "enable_pitch_damping", false)?,
        enable_precession_nutation: opt_bool(h, "enable_precession_nutation", false)?,
        use_rk4: opt_bool(h, "use_rk4", true)?,
        use_adaptive_rk45: opt_bool(h, "use_adaptive_rk45", true)?,
        tipoff_yaw: opt_f64(h, "tipoff_yaw_degrees", 0.0)? * DEGREES_TO_RADIANS,
        tipoff_decay_distance: opt_f64(h, "tipoff_decay_distance_yards", 50.0)? * YARDS_TO_METERS,
        // powder sensitivity
        use_powder_sensitivity: opt_bool(h, "use_powder_sensitivity", false)?,
        // (m/s)/C, NOT fps/F
        powder_temp_sensitivity: opt_f64(
            h,
            "powder_temp_sensitivity",
            DEFAULT_POWDER_SENSITIVITY_MPS_PER_C,
        )?,
        powder_temp: (opt_f64(h, "powder_temp_f", DEFAULT_POWDER_TEMP_F)? - 32.0) * 5.0 / 9.0,
        powder_temp_curve: extract_powder_curve(h)?,
        powder_curve_temp_c: h
            .lookup::<_, Option<f64>>("powder_curve_temp_f")?
            .map(|tf| (tf - 32.0) * 5.0 / 9.0),
        // wind shear
        enable_wind_shear,
        wind_shear_model,
        // sampling
        enable_trajectory_sampling: opt_bool(h, "enable_trajectory_sampling", false)?,
        // BC segments
        use_bc_segments: opt_bool(h, "use_bc_segments", false)?,
        bc_segments: extract_bc_segments(h)?,
        bc_segments_data: if bc_seg_data.is_empty() {
            None
        } else {
            Some(bc_seg_data)
        },
        // metadata
        manufacturer: h.lookup::<_, Option<String>>("manufacturer")?,
        bullet_model: h.lookup::<_, Option<String>>("bullet_model")?,
        bullet_id: h.lookup::<_, Option<String>>("bullet_id")?,
        bullet_cluster: h.lookup::<_, Option<usize>>("bullet_cluster")?,
        ..Default::default()
    };

    // ground_threshold / sample_interval have non-trivial engine defaults (-100 m / 10 m);
    // only override them if the caller supplied a value (in yards -> meters).
    if let Some(gt) = h.lookup::<_, Option<f64>>("ground_threshold_yards")? {
        inputs.ground_threshold = gt * YARDS_TO_METERS;
    }
    if let Some(si) = h.lookup::<_, Option<f64>>("sample_interval_yards")? {
        inputs.sample_interval = si * YARDS_TO_METERS;
    }

    Ok(inputs)
}

/// Calculate a trajectory from an imperial Ruby hash. Returns a Ruby hash.
///
/// A key left out flies the CLI's `trajectory` default (README "API Reference" lists each):
/// G1, the Miller twist, 1000 yd of range, 59 °F / 29.92 inHg / 50 % air at sea level,
/// adaptive RK45. Two differ from the CLI and are kept: the bore sits at 0 with the ground
/// 100 m below it, so the flight never stops at the ground (the CLI's bore is 60 in up and the
/// flight stops at the ground unless `--ignore-ground-impact`), and the muzzle angle is flown
/// as given.
///
/// By default the stated `muzzle_angle_degrees` is flown as given (0 = a level bore) and
/// `zero_distance_yards` is not used to aim. With `"auto_zero" => true` and a muzzle angle of 0,
/// the angle that zeroes on the LINE OF SIGHT at `zero_distance_yards` is solved first (same
/// wind and atmosphere as the flight, as the CLI's `trajectory --auto-zero` does) and flown. A
/// non-zero `muzzle_angle_degrees` wins: it is flown as given and nothing is solved.
///
/// Each point's `y` is the height on a scale where the muzzle sits at `muzzle_height` (0 by
/// default); `drop_inches` is the distance BELOW the line of sight (negative = above), the sign
/// of the engine's sampled drop.
/// The line of sight is horizontal at `muzzle_height + sight_height`.
fn solve_trajectory(ruby: &magnus::Ruby, h: RHash) -> Result<RHash, Error> {
    let mut inputs = build_inputs(ruby, &h)?;
    let wind = build_wind(&h)?;
    let (atmosphere, presence) = build_atmosphere(&h)?;
    fly_in_air(&mut inputs, &atmosphere);
    let line_of_sight_m = inputs.muzzle_height + inputs.sight_height;

    if opt_bool(&h, "auto_zero", false)? && inputs.muzzle_angle == 0.0 {
        let zero_distance_m = inputs.target_distance;
        // Zero on the line of sight, the same call `calculate_zero_angle` makes.
        let angle = calculate_zero_angle_with_station_presence(
            inputs.clone(),
            zero_distance_m,
            line_of_sight_m,
            wind.clone(),
            atmosphere.clone(),
            presence,
        )
        .map_err(|e| {
            Error::new(
                ruby.exception_runtime_error(),
                format!(
                    "Unable to find zero angle for zero distance {}: {e}",
                    zero_distance_m / YARDS_TO_METERS
                ),
            )
        })?;
        // A zero copied onto separate flight inputs carries the horizontal zero offsets in
        // azimuth (the elevation angle cannot); both are 0 unless set.
        let bias = inputs.windage_zero_bias_rad(zero_distance_m);
        inputs.muzzle_angle = angle;
        inputs.azimuth_angle += bias;
    }

    let mut solver =
        TrajectorySolver::new_with_station_presence(inputs, wind, atmosphere, presence);
    let segs = extract_wind_segments(&h)?;
    if !segs.is_empty() {
        solver.set_wind_segments(segs);
    }
    let max_range_yards = h
        .lookup::<_, Option<f64>>("max_range_yards")?
        .unwrap_or(DEFAULT_MAX_RANGE_YARDS);
    solver.set_max_range(max_range_yards * YARDS_TO_METERS);
    if let Some(ts) = h.lookup::<_, Option<f64>>("time_step_seconds")? {
        solver.set_time_step(ts);
    }

    let result = solver
        .solve()
        .map_err(|e| Error::new(ruby.exception_runtime_error(), e.to_string()))?;

    let out = ruby.hash_new();
    out.aset("max_range_yards", result.max_range / YARDS_TO_METERS)?;
    out.aset("max_height_yards", result.max_height / YARDS_TO_METERS)?;
    out.aset("time_of_flight", result.time_of_flight)?;
    out.aset("impact_velocity_fps", result.impact_velocity / FPS_TO_MPS)?;
    out.aset("impact_energy_ftlbs", result.impact_energy * JOULES_TO_FTLBS)?;

    let points = ruby.ary_new();
    for point in &result.points {
        let ph = ruby.hash_new();
        ph.aset("time", point.time)?;
        ph.aset("x", point.position.x / YARDS_TO_METERS)?;
        ph.aset("y", point.position.y / YARDS_TO_METERS)?;
        ph.aset("z", point.position.z / YARDS_TO_METERS)?;
        ph.aset("velocity_fps", point.velocity_magnitude / FPS_TO_MPS)?;
        ph.aset("energy_ftlbs", point.kinetic_energy * JOULES_TO_FTLBS)?;
        ph.aset(
            "drop_inches",
            (line_of_sight_m - point.position.y) * METERS_TO_INCHES,
        )?;
        points.push(ph)?;
    }
    out.aset("points", points)?;

    // Rich output (present only when the corresponding feature produced Some).
    if let Some(samples) = &result.sampled_points {
        let arr = ruby.ary_new();
        for s in samples {
            let sh = ruby.hash_new();
            sh.aset("distance_yards", s.distance_m / YARDS_TO_METERS)?;
            sh.aset("drop_inches", s.drop_m * METERS_TO_INCHES)?;
            sh.aset("wind_drift_inches", s.wind_drift_m * METERS_TO_INCHES)?;
            sh.aset("velocity_fps", s.velocity_mps / FPS_TO_MPS)?;
            sh.aset("energy_ftlbs", s.energy_j * JOULES_TO_FTLBS)?;
            sh.aset("time", s.time_s)?;
            let flags = ruby.ary_new();
            for f in &s.flags {
                flags.push(format!("{:?}", f))?;
            }
            sh.aset("flags", flags)?;
            arr.push(sh)?;
        }
        out.aset("sampled_points", arr)?;
    }
    if let Some(aj) = &result.aerodynamic_jump {
        let jh = ruby.hash_new();
        jh.aset("vertical_jump_moa", aj.vertical_jump_moa)?;
        jh.aset("horizontal_jump_moa", aj.horizontal_jump_moa)?;
        jh.aset("jump_angle_rad", aj.jump_angle_rad)?;
        jh.aset("magnus_component_moa", aj.magnus_component_moa)?;
        jh.aset("yaw_component_moa", aj.yaw_component_moa)?;
        jh.aset("stabilization_factor", aj.stabilization_factor)?;
        out.aset("aerodynamic_jump", jh)?;
    }
    if let Some(a) = &result.angular_state {
        let ah = ruby.hash_new();
        ah.aset("pitch_angle", a.pitch_angle)?;
        ah.aset("yaw_angle", a.yaw_angle)?;
        ah.aset("pitch_rate", a.pitch_rate)?;
        ah.aset("yaw_rate", a.yaw_rate)?;
        ah.aset("precession_angle", a.precession_angle)?;
        ah.aset("nutation_phase", a.nutation_phase)?;
        out.aset("angular_state", ah)?;
    }
    if let Some(v) = result.max_yaw_angle {
        out.aset("max_yaw_angle_rad", v)?;
    }
    if let Some(v) = result.max_precession_angle {
        out.aset("max_precession_angle_rad", v)?;
    }
    if let Some(v) = result.min_pitch_damping {
        out.aset("min_pitch_damping", v)?;
    }
    if let Some(v) = result.transonic_mach {
        out.aset("transonic_mach", v)?;
    }

    Ok(out)
}

/// Solve for the launch angle that zeroes at a target distance.
///
/// `target_height_inches` is an OFFSET from the line of sight, positive up. 0 (the default)
/// zeroes on the line of sight, as the CLI's `ballistics zero` does; the bore line is one
/// sight height below it.
fn calculate_zero_angle(ruby: &magnus::Ruby, h: RHash) -> Result<RHash, Error> {
    let mut inputs = build_inputs(ruby, &h)?;
    let target_yd: f64 = h.fetch("target_distance_yards")?;
    let target_offset_in: f64 = h.lookup2("target_height_inches", 0.0)?;
    // The engine takes an ABSOLUTE height in the sight-line frame (bore at muzzle_height, line
    // of sight at muzzle_height + sight_height); the hash value is an offset from the line of sight.
    let target_height_m =
        inputs.muzzle_height + inputs.sight_height + target_offset_in * INCHES_TO_METERS;
    let wind = build_wind(&h)?;
    let (atmosphere, presence) = build_atmosphere(&h)?;
    fly_in_air(&mut inputs, &atmosphere);

    let rad = calculate_zero_angle_with_station_presence(
        inputs,
        target_yd * YARDS_TO_METERS,
        target_height_m,
        wind,
        atmosphere,
        presence,
    )
    .map_err(|e| {
        Error::new(
            ruby.exception_runtime_error(),
            format!("Unable to find zero angle for target distance {target_yd}: {e}"),
        )
    })?;

    let out = ruby.hash_new();
    out.aset("zero_angle_radians", rad)?;
    out.aset("zero_angle_degrees", rad / DEGREES_TO_RADIANS)?;
    out.aset("zero_angle_moa", rad / DEGREES_TO_RADIANS * 60.0)?;
    Ok(out)
}

/// Monte Carlo dispersion. Reads `base_inputs` sub-hash (or the top-level hash) for the
/// bullet, plus std-dev params, and returns per-shot ranges/velocities/positions + hit prob.
///
/// The geometry and air left out are the CLI's `monte-carlo`: the bore 1.5 m above the ground,
/// the ground at 0, 59 °F / 1013.25 hPa / 50 % at sea level (an `atmosphere` hash is not read).
/// The spreads left out are this binding's own, not the CLI's: num_simulations 1000 (the
/// CLI's too), velocity 0 fps (CLI 1.0), angle 0.001 rad (CLI 0.1 deg = 0.001745 rad),
/// azimuth 0.001 rad (CLI half the angle SD), BC 0.01 (the CLI's too), wind speed 0 mph
/// (CLI 1.0). hit_radius_inches 11.81 (0.3 m) is the CLI's `--target-radius` default.
fn monte_carlo(ruby: &magnus::Ruby, h: RHash) -> Result<RHash, Error> {
    let base = match h.lookup::<_, Option<RHash>>("base_inputs")? {
        Some(b) => b,
        None => h,
    };
    let mut inputs = build_inputs(ruby, &base)?;
    // The CLI's `monte-carlo` geometry for what the hash leaves out: the bore 1.5 m above the
    // ground and the ground at 0, so a trial that reaches the ground ends there. (`solve` and
    // `calculate_zero_angle` keep a bore at 0 and the ground 100 m below it.)
    if base.lookup::<_, Option<f64>>("muzzle_height_inches")?.is_none() {
        inputs.muzzle_height = MONTE_CARLO_BORE_HEIGHT_M;
    }
    if base.lookup::<_, Option<f64>>("ground_threshold_yards")?.is_none() {
        inputs.ground_threshold = MONTE_CARLO_GROUND_M;
    }

    let params = MonteCarloParams {
        num_simulations: opt_usize(&h, "num_simulations", 1000)?,
        velocity_std_dev: opt_f64(&h, "velocity_std_dev_fps", 0.0)? * FPS_TO_MPS,
        angle_std_dev: opt_f64(&h, "angle_std_dev_radians", 0.001)?,
        bc_std_dev: opt_f64(&h, "bc_std_dev", 0.01)?,
        wind_speed_std_dev: opt_f64(&h, "wind_speed_std_dev_mph", 0.0)? * MPH_TO_MPS,
        target_distance: h
            .lookup::<_, Option<f64>>("target_distance_yards")?
            .map(|y| y * YARDS_TO_METERS),
        base_wind_speed: opt_f64(&h, "base_wind_speed_mph", 0.0)? * MPH_TO_MPS,
        base_wind_direction: opt_f64(&h, "base_wind_direction_degrees", 0.0)? * DEGREES_TO_RADIANS,
        azimuth_std_dev: opt_f64(&h, "azimuth_std_dev_radians", 0.001)?,
    };

    let res = run_monte_carlo(inputs, params)
        .map_err(|e| Error::new(ruby.exception_runtime_error(), e.to_string()))?;

    let out = ruby.hash_new();
    out.aset(
        "ranges_yards",
        res.ranges
            .iter()
            .map(|m| m / YARDS_TO_METERS)
            .collect::<Vec<f64>>(),
    )?;
    out.aset(
        "impact_velocities_fps",
        res.impact_velocities
            .iter()
            .map(|v| v / FPS_TO_MPS)
            .collect::<Vec<f64>>(),
    )?;
    let positions = ruby.ary_new();
    for p in &res.impact_positions {
        let ph = ruby.hash_new();
        ph.aset("vertical_inches", p.y * METERS_TO_INCHES)?; // McCoy Y = vertical
        ph.aset("lateral_inches", p.z * METERS_TO_INCHES)?; // McCoy Z = lateral
        positions.push(ph)?;
    }
    out.aset("impact_positions", positions)?;
    let radius_m = opt_f64(&h, "hit_radius_inches", 0.3 * METERS_TO_INCHES)? / METERS_TO_INCHES;
    out.aset("hit_probability", res.hit_probability(radius_m))?;
    out.aset("num_simulations", res.ranges.len())?;
    Ok(out)
}

/// Raw pass-through to the engine's versioned JSON command bridge.
///
/// One string in (a full request envelope), one string out (a full response envelope).
/// This is deliberately NOT a typed wrapper: `ballistics_engine::bridge::bridge_call`
/// dispatches every bridge command — `meta.capabilities`, `meta.version`, `solve`,
/// the `card.*` family, `profile.*`, the `true.*` truing family, `bc5d.info` — from
/// one entry point, so mirroring the per-command DTOs here would be a large surface
/// that goes stale on every engine release. `solve` in particular is this binding's
/// only route to `corrections.bc5d_table_path` and `atmosphere.pressure_reference`,
/// neither of which the hash-based `solve` above reaches; it also reaches
/// `effects.wind_shear_model` as a validated enum (the hash surface has its own
/// `enable_wind_shear` / `wind_shear_model` pair, which accepts any string and maps
/// an unrecognized one to the power law rather than reporting it).
///
/// Failures are IN BAND: the bridge is `catch_unwind`-guarded, never panics, and
/// reports every error as `{"ok":false,"error":{...}}` inside the returned JSON.
/// So this raises nothing and parses nothing — the caller owns the envelope and
/// decides whether to `JSON.parse` it.
///
///     env = { api_version: 1, command: "meta.version", request: {} }
///     JSON.parse(BallisticsEngine.bridge_call(JSON.generate(env)))
///     # => {"ok"=>true, "api_version"=>1, "engine_version"=>"0.36.3", ...}
fn bridge_call(request_json: String) -> String {
    ballistics_engine::bridge::bridge_call(&request_json)
}

#[magnus::init]
fn init(ruby: &magnus::Ruby) -> Result<(), Error> {
    let module = ruby.define_module("BallisticsEngine")?;
    module.define_module_function("solve", function!(solve_trajectory, 1))?;
    module.define_module_function("calculate_zero_angle", function!(calculate_zero_angle, 1))?;
    module.define_module_function("monte_carlo", function!(monte_carlo, 1))?;
    module.define_module_function("bridge_call", function!(bridge_call, 1))?;
    Ok(())
}
