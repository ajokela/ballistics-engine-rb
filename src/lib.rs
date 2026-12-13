use magnus::{function, prelude::*, r_hash::ForEach, Error, RArray, RHash, RString, Ruby, Symbol, Value};
use ballistics_engine::{
    AtmosphericConditions, BCSegmentData, BallisticInputs, BallisticsError, DragModel, MonteCarloParams, MonteCarloResults,
    StationAtmospherePresence, TrajectorySolver, WindConditions, DEFAULT_HIT_RADIUS_M,
    calculate_zero_angle_with_station_presence, run_monte_carlo_with_station_presence,
};
use ballistics_engine::atmosphere::{AirField, AirUnits};
use ballistics_engine::cli_api::UnitSystem;
use ballistics_engine::wind::WindSegment;

// Unit conversions: the engine's exact constants, each a definition or the reciprocal of one,
// so the gem converts every unit with the factor the engine and the CLI use (engine 0.53.0).
// Through 0.52.0 the gem used rounded factors for three of them: 33.8639 hPa per inHg,
// 39.37007874 in per m and 0.737562 ft-lbf per J.
use ballistics_engine::constants::{
    FOOT_POUNDS_PER_JOULE as JOULES_TO_FTLBS, FPS_TO_MPS, GRAINS_TO_KG,
    HPA_PER_INHG as INHG_TO_HPA, INCHES_PER_METER as METERS_TO_INCHES,
    METERS_PER_FOOT as FEET_TO_METERS, METERS_PER_INCH as INCHES_TO_METERS,
    METERS_PER_YARD as YARDS_TO_METERS, MPS_PER_MPH as MPH_TO_MPS, STANDARD_PRESSURE_HPA,
};
/// km/h per mph, exact by definition (1 mi = 1.609344 km), for the engine's km/h wind segments.
const MPH_TO_KMH: f64 = 1.609344;
const DEGREES_TO_RADIANS: f64 = std::f64::consts::PI / 180.0;

// Defaults taken from the CLI, so that a key left out flies what the CLI flies when the same
// flag is left out.
/// The refusal every hash function gives a `bc` without its `drag_model` (the owner's rule: a BC
/// is never flown without the drag model the caller named). The CLI is unchanged: its `-b`
/// without `--drag-model` is G1, as it always was.
fn bc_without_drag_model(bc_key: &str, bc: &str) -> String {
    format!(
        "{bc_key} {bc} was given without drag_model; a BC means nothing without the drag model \
         it was published for, so pass drag_model (g1, g2, g5, g6, g7, g8, gi, gs or ra4)."
    )
}
/// `max_range_yards` left out: the CLI's `trajectory --max-range` default, 1000 yd.
const DEFAULT_MAX_RANGE_YARDS: f64 = 1000.0;
/// `powder_temp_sensitivity` left out: the CLI's 1 fps per degree F, in this key's unit, m/s
/// per degree C (0.54864).
const DEFAULT_POWDER_SENSITIVITY_MPS_PER_C: f64 = FPS_TO_MPS * 9.0 / 5.0;
/// `powder_temp_f` left out: the CLI's linear-model reference temperature, 70 F.
const DEFAULT_POWDER_TEMP_F: f64 = 70.0;
/// An `atmosphere` temperature left out: the CLI's imperial 59 F. A pressure left out is the
/// ICAO 1013.25 hPa (`STANDARD_PRESSURE_HPA`, 29.9213 inHg) in every function, as the CLI's
/// imperial `--pressure` left out from engine 0.53.0. Through 0.52.0 `solve` and
/// `calculate_zero_angle` took 29.92 inHg (1013.21 hPa), then the CLI's imperial default.
const DEFAULT_TEMPERATURE_F: f64 = 59.0;
/// `monte_carlo` geometry left out: the CLI's `monte-carlo` bore 1.5 m above the ground, with
/// the ground at 0, so a trial that falls to the ground ends there.
const MONTE_CARLO_BORE_HEIGHT_M: f64 = 1.5;
const MONTE_CARLO_GROUND_M: f64 = 0.0;

/// The names `wind_shear_model` takes, each with the model it flies: the CLI's
/// `--wind-shear-model` names and aliases (`WindShearModelArg`), matched in any letter case.
const WIND_SHEAR_MODELS: &[(&str, &str)] = &[
    ("none", "none"),
    ("logarithmic", "logarithmic"),
    ("power_law", "power_law"),
    ("power-law", "power_law"),
    ("powerlaw", "power_law"),
    ("exponential", "power_law"),
    ("ekman_spiral", "ekman_spiral"),
    ("ekman-spiral", "ekman_spiral"),
    ("ekman", "ekman_spiral"),
    ("custom_layers", "custom_layers"),
    ("custom-layers", "custom_layers"),
    ("custom", "custom_layers"),
];

// The keys each function reads. A key a function does not read is not an error (a caller may
// pass one hash to several functions), but it is never silently ignored either: `warn_unread`
// names it, with the nearest key it reads when one is within two edits.

/// Read by `build_inputs`, `build_wind` and `build_atmosphere`, so by every function.
const SHOT_KEYS: &[&str] = &[
    "bc", "bullet_weight_grains", "muzzle_velocity_fps", "bullet_diameter_inches",
    "bullet_length_inches", "plastic_tip_length_inches", "sight_height_inches", "zero_distance_yards", "drag_model",
    "shooting_angle_degrees", "azimuth_angle_degrees", "twist_rate_inches", "is_right_twist",
    "muzzle_height_inches", "target_height_inches", "ground_threshold_yards",
    "enable_aerodynamic_jump", "enable_advanced_effects", "enable_magnus", "enable_coriolis",
    "latitude_degrees", "shot_direction_degrees", "use_enhanced_spin_drift", "use_form_factor",
    "use_cluster_bc", "enable_pitch_damping", "enable_precession_nutation", "use_rk4",
    "use_adaptive_rk45", "tipoff_yaw_degrees", "tipoff_decay_distance_yards",
    "use_powder_sensitivity", "powder_temp_sensitivity", "powder_temp_f", "powder_temp_curve",
    "powder_curve_temp_f", "enable_wind_shear", "wind_shear_model", "use_bc_segments",
    "bc_segments", "bc_segments_data", "manufacturer", "bullet_model", "bullet_id",
    "bullet_cluster", "wind", "atmosphere", "wind_layers",
];
/// Read by `solve` only.
const SOLVE_KEYS: &[&str] = &[
    "muzzle_angle_degrees", "auto_zero", "wind_segments", "max_range_yards", "time_step_seconds",
    "enable_trajectory_sampling", "sample_interval_yards",
];
/// Read by `calculate_zero_angle` only.
const ZERO_KEYS: &[&str] = &["target_distance_yards"];
/// Read by `monte_carlo` with the shot (top level, or inside `base_inputs`).
const MONTE_CARLO_SHOT_KEYS: &[&str] = &["muzzle_angle_degrees", "auto_zero"];
/// Read by `monte_carlo` at the top level only.
const MONTE_CARLO_KEYS: &[&str] = &[
    "num_simulations", "velocity_std_dev_fps", "angle_std_dev_radians", "bc_std_dev",
    "wind_speed_std_dev_mph", "azimuth_std_dev_radians", "target_distance_yards",
    "base_wind_speed_mph", "base_wind_direction_degrees", "hit_radius_inches", "base_inputs",
];
/// Keys `solve` reads that the engine's Monte Carlo cannot take. `monte_carlo` refuses them
/// rather than flying without them.
const MONTE_CARLO_REFUSED: &[(&str, &str)] = &[
    (
        "max_range_yards",
        "every trial flies until it reaches the ground or twice the target distance (at least 2000 m)",
    ),
    ("time_step_seconds", "every trial flies the engine's default 0.001 s step"),
    ("wind_segments", "every trial flies one base wind; give it as \"wind\""),
];
const ATMOSPHERE_KEYS: &[&str] = &["temperature_f", "pressure_inhg", "humidity_percent", "altitude_feet"];
const WIND_KEYS: &[&str] = &["speed_mph", "direction_degrees"];
const BC_SEGMENT_KEYS: &[&str] = &["velocity_min_fps", "velocity_max_fps", "bc", "bc_value"];

// Typed wrappers around RHash::lookup2 — magnus's lookup2<T,U,V> can't infer the output
// type V from the default U, so give each call site a concrete return type here.
fn opt_f64(h: &RHash, key: &str, default: f64) -> Result<f64, Error> {
    h.lookup2(key, default)
}
/// A boolean key: `true` or `false`, and nil or left out is the default. Anything else raises
/// ArgumentError. Before 0.52.0 any value was read by Ruby truthiness, so `"false"`, `0` and
/// `"no"` all read as true, and nil read as false whatever the default.
fn opt_bool(h: &RHash, key: &str, default: bool) -> Result<bool, Error> {
    let ruby = Ruby::get_with(*h);
    match h.get(key) {
        None => Ok(default),
        Some(v) if v.is_nil() => Ok(default),
        Some(v) if v.is_kind_of(ruby.class_true_class()) => Ok(true),
        Some(v) if v.is_kind_of(ruby.class_false_class()) => Ok(false),
        Some(v) => Err(Error::new(
            ruby.exception_arg_error(),
            format!(
                "invalid value {} for '{key}' [possible values: true, false]",
                v.inspect()
            ),
        )),
    }
}
/// The message of the engine's refusal of a solve, raised as RuntimeError, in this gem's units
/// as the CLI's imperial terminal states it (fps, mph, feet, degrees Fahrenheit): a flight carried
/// above the modelled atmosphere (an absurd muzzle velocity or wind) names its speeds in fps and
/// mph (engine 0.53.0; 0.52.0 refused such a flight as air colder than absolute zero, blaming the
/// temperature), and air that cannot exist aloft names `atmosphere.temperature_f` in degrees
/// Fahrenheit and its height in feet. Any other error is the engine's own words.
fn engine_message(e: BallisticsError) -> String {
    e.in_terminal_words(UnitSystem::Imperial, "atmosphere.temperature_f")
        .to_string()
}

/// The refusal of the air the `atmosphere` hash states, in the hash's own words and units
/// (`atmosphere.temperature_f = -460 °F: ...`, `atmosphere.humidity_percent = 150: ...`), or
/// nothing when it flies. Raised before any flight, so every function words it alike; left to the
/// engine it named the temperature in degrees Celsius whatever unit the hash used.
fn check_air(
    ruby: &Ruby,
    atmosphere: &AtmosphericConditions,
    presence: StationAtmospherePresence,
) -> Result<(), Error> {
    let fields = [
        AirField::named("atmosphere.humidity_percent"),
        AirField::named("atmosphere.temperature_f"),
        AirField::named("atmosphere.pressure_inhg"),
        AirField::named("atmosphere.altitude_feet"),
    ];
    match atmosphere.air_refusal(presence, fields, atmosphere.humidity, AirUnits::IMPERIAL) {
        Some(refusal) => Err(Error::new(ruby.exception_runtime_error(), refusal.to_string())),
        None => Ok(()),
    }
}

/// True when the hash holds the key with a value other than nil.
fn given(h: &RHash, key: &str) -> bool {
    h.get(key).is_some_and(|v| !v.is_nil())
}
fn opt_usize(h: &RHash, key: &str, default: usize) -> Result<usize, Error> {
    h.lookup2(key, default)
}

/// Levenshtein distance, for naming the key a misspelled one was probably meant to be.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// The first key of `valid` nearest to `key`, if it is within two edits.
fn nearest_key(key: &str, valid: &[&[&'static str]]) -> Option<&'static str> {
    valid
        .iter()
        .flat_map(|set| set.iter().copied())
        .map(|k| (edit_distance(key, k), k))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k)
}

/// Names a caller brings from another surface (`fast_integrate`'s and the engine's own field
/// names, the CLI's flags, the other bindings) that no key of this gem reads, with the key that
/// does: `(scope, name, what to give instead)`. The edit distance cannot find these (the nearest
/// key to `enable_spin_drift` is nothing near, but the switch is `use_enhanced_spin_drift`), so a
/// warning names the key from this table first. The scope is the sub-hash the name was found in:
/// None for the top level.
const KEY_ALIASES: &[(Option<&str>, &str, &str)] = &[
    (None, "enable_spin_drift", "\"use_enhanced_spin_drift\""),
    (None, "use_spin_drift", "\"use_enhanced_spin_drift\""),
    (None, "enable_enhanced_spin_drift", "\"use_enhanced_spin_drift\""),
    (None, "ballistic_coefficient", "\"bc\""),
    (None, "bc_value", "\"bc\""),
    (None, "bullet_mass", "\"bullet_weight_grains\""),
    (None, "bullet_weight", "\"bullet_weight_grains\""),
    (None, "weight_grains", "\"bullet_weight_grains\""),
    (None, "mass_grains", "\"bullet_weight_grains\""),
    (None, "muzzle_velocity", "\"muzzle_velocity_fps\", in feet per second"),
    (None, "muzzle_velocity_mps", "\"muzzle_velocity_fps\", in feet per second"),
    (None, "velocity_fps", "\"muzzle_velocity_fps\""),
    (None, "bullet_diameter", "\"bullet_diameter_inches\""),
    (None, "caliber_inches", "\"bullet_diameter_inches\""),
    (None, "caliber", "\"bullet_diameter_inches\""),
    (None, "diameter_inches", "\"bullet_diameter_inches\""),
    (None, "bullet_length", "\"bullet_length_inches\""),
    (None, "plastic_tip_length", "\"plastic_tip_length_inches\""),
    (None, "plastic_tip", "\"plastic_tip_length_inches\""),
    (None, "tip_length_inches", "\"plastic_tip_length_inches\""),
    (None, "sight_height", "\"sight_height_inches\""),
    (None, "muzzle_height", "\"muzzle_height_inches\""),
    (None, "target_height", "\"target_height_inches\""),
    (None, "zero_distance", "\"zero_distance_yards\""),
    (None, "target_distance", "\"target_distance_yards\" for calculate_zero_angle and monte_carlo"),
    (None, "ground_threshold", "\"ground_threshold_yards\""),
    (None, "twist_rate", "\"twist_rate_inches\""),
    (None, "is_twist_right", "\"is_right_twist\""),
    (None, "right_twist", "\"is_right_twist\""),
    (None, "shooting_angle", "\"shooting_angle_degrees\""),
    (None, "muzzle_angle", "\"muzzle_angle_degrees\""),
    (None, "azimuth_angle", "\"azimuth_angle_degrees\""),
    (None, "latitude", "\"latitude_degrees\""),
    (None, "tipoff_yaw", "\"tipoff_yaw_degrees\""),
    (None, "tipoff_decay_distance", "\"tipoff_decay_distance_yards\""),
    (None, "powder_temp", "\"powder_temp_f\""),
    (None, "powder_curve_temp_c", "\"powder_curve_temp_f\""),
    (None, "max_range", "\"max_range_yards\""),
    (None, "time_step", "\"time_step_seconds\""),
    (None, "sample_interval", "\"sample_interval_yards\""),
    (None, "temperature", "\"temperature_f\" inside \"atmosphere\""),
    (None, "temperature_f", "\"temperature_f\" inside \"atmosphere\""),
    (None, "pressure", "\"pressure_inhg\" inside \"atmosphere\""),
    (None, "pressure_inhg", "\"pressure_inhg\" inside \"atmosphere\""),
    (None, "humidity", "\"humidity_percent\" inside \"atmosphere\""),
    (None, "humidity_percent", "\"humidity_percent\" inside \"atmosphere\""),
    (None, "altitude", "\"altitude_feet\" inside \"atmosphere\""),
    (None, "altitude_feet", "\"altitude_feet\" inside \"atmosphere\""),
    (None, "wind_speed", "\"speed_mph\" inside \"wind\""),
    (None, "wind_speed_mph", "\"speed_mph\" inside \"wind\""),
    (None, "wind_direction", "\"direction_degrees\" inside \"wind\""),
    (None, "wind_direction_degrees", "\"direction_degrees\" inside \"wind\""),
    (None, "wind_angle", "\"direction_degrees\" inside \"wind\""),
    (None, "num_samples", "\"num_simulations\""),
    (None, "num_trials", "\"num_simulations\""),
    (None, "velocity_std_dev", "\"velocity_std_dev_fps\""),
    (None, "angle_std_dev", "\"angle_std_dev_radians\""),
    (None, "azimuth_std_dev", "\"azimuth_std_dev_radians\""),
    (None, "wind_speed_std_dev", "\"wind_speed_std_dev_mph\""),
    (None, "hit_radius", "\"hit_radius_inches\""),
    (Some("\"wind\""), "speed", "\"speed_mph\""),
    (Some("\"wind\""), "speed_mps", "\"speed_mph\", in miles per hour"),
    (Some("\"wind\""), "direction", "\"direction_degrees\""),
    (Some("\"wind\""), "angle", "\"direction_degrees\""),
    (Some("\"atmosphere\""), "temperature", "\"temperature_f\", in degrees Fahrenheit"),
    (Some("\"atmosphere\""), "temperature_c", "\"temperature_f\", in degrees Fahrenheit"),
    (Some("\"atmosphere\""), "pressure", "\"pressure_inhg\", in inches of mercury"),
    (Some("\"atmosphere\""), "pressure_hpa", "\"pressure_inhg\", in inches of mercury"),
    (Some("\"atmosphere\""), "humidity", "\"humidity_percent\""),
    (Some("\"atmosphere\""), "altitude", "\"altitude_feet\""),
    (Some("\"atmosphere\""), "altitude_m", "\"altitude_feet\", in feet"),
];

/// What to give instead of `name`, from [`KEY_ALIASES`], for a key found in `scope`.
fn alias_for(scope: Option<&str>, name: &str) -> Option<&'static str> {
    KEY_ALIASES
        .iter()
        .find(|(s, n, _)| *s == scope && *n == name)
        .map(|(_, _, instead)| *instead)
}

/// Warn (Kernel#warn) about every key of `h` that `func` does not read. `scope` names the
/// sub-hash `h` is, if any; `hint` is added to the warning of a key that is valid elsewhere.
fn warn_unread(
    ruby: &Ruby,
    func: &str,
    scope: Option<&str>,
    h: &RHash,
    valid: &[&[&'static str]],
    misplaced: Option<(&[&[&'static str]], &str)>,
) -> Result<(), Error> {
    let mut keys: Vec<Value> = Vec::new();
    h.foreach(|k: Value, _v: Value| {
        keys.push(k);
        Ok(ForEach::Continue)
    })?;
    let place = scope.map(|s| format!(" in {s}")).unwrap_or_default();
    for k in keys {
        let msg = if let Some(rs) = RString::from_value(k) {
            let name = rs.to_string()?;
            if valid.iter().any(|set| set.contains(&name.as_str())) {
                continue;
            }
            let note = match misplaced {
                Some((elsewhere, why)) if elsewhere.iter().any(|set| set.contains(&name.as_str())) => {
                    format!(" ({why})")
                }
                _ => match alias_for(scope, &name) {
                    Some(instead) => format!(" (did you mean {instead}?)"),
                    None => match nearest_key(&name, valid) {
                        Some(near) => format!(" (did you mean \"{near}\"?)"),
                        None => String::new(),
                    },
                },
            };
            format!("BallisticsEngine.{func} ignores key \"{name}\"{place}{note}")
        } else if let Some(sym) = Symbol::from_value(k) {
            let name = sym.name()?.to_string();
            let note = match alias_for(scope, &name) {
                Some(instead) => format!(": did you mean {instead}?"),
                None => match nearest_key(&name, valid) {
                    Some(near) => format!(": did you mean \"{near}\"?"),
                    None => String::new(),
                },
            };
            format!("BallisticsEngine.{func} ignores key :{name}{place} (keys are strings{note})")
        } else {
            format!("BallisticsEngine.{func} ignores key {}{place} (keys are strings)", k.inspect())
        };
        ruby.module_kernel().funcall::<_, _, Value>("warn", (msg,))?;
    }
    Ok(())
}

/// Warn about the unread keys of the sub-hashes every function reads the same way: `wind`,
/// `atmosphere` and each hash entry of `bc_segments_data`.
fn warn_unread_shot_parts(ruby: &Ruby, func: &str, h: &RHash) -> Result<(), Error> {
    if let Some(Some(w)) = h.get("wind").map(RHash::from_value) {
        warn_unread(ruby, func, Some("\"wind\""), &w, &[WIND_KEYS], None)?;
    }
    if let Some(Some(a)) = h.get("atmosphere").map(RHash::from_value) {
        warn_unread(ruby, func, Some("\"atmosphere\""), &a, &[ATMOSPHERE_KEYS], None)?;
    }
    if let Some(Some(arr)) = h.get("bc_segments_data").map(RArray::from_value) {
        for i in 0..arr.len() {
            if let Ok(seg) = arr.entry::<RHash>(i as isize) {
                let scope = format!("\"bc_segments_data\" entry {i}");
                warn_unread(ruby, func, Some(&scope), &seg, &[BC_SEGMENT_KEYS], None)?;
            }
        }
    }
    Ok(())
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

/// `wind_layers`: an array of hashes `{"height_feet", "speed_mph", "direction_degrees"}` (feet above
/// the ground, mph, the direction the wind comes FROM on the `wind` hash's scale: 0 = headwind,
/// 90 = from the right), which the `custom_layers` wind shear model flies. The layers are the wind,
/// so the engine refuses them beside a `wind` speed or wind segments.
fn extract_wind_layers(
    ruby: &magnus::Ruby,
    h: &RHash,
) -> Result<Vec<ballistics_engine::wind_shear::WindLayer>, Error> {
    let Some(arr) = h.lookup::<_, Option<RArray>>("wind_layers")? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for i in 0..arr.len() {
        let layer = arr.entry::<RHash>(i as isize).map_err(|_| {
            Error::new(
                ruby.exception_arg_error(),
                format!("wind_layers[{i}] must be a hash with height_feet, speed_mph and direction_degrees"),
            )
        })?;
        let mut keys = Vec::new();
        layer.foreach(|k: Value, _v: Value| {
            keys.push(String::try_convert(k).unwrap_or_default());
            Ok(ForEach::Continue)
        })?;
        for k in &keys {
            if !matches!(k.as_str(), "height_feet" | "speed_mph" | "direction_degrees") {
                return Err(Error::new(
                    ruby.exception_arg_error(),
                    format!(
                        "wind_layers[{i}]: unknown key '{k}': a layer is \
                         {{\"height_feet\", \"speed_mph\", \"direction_degrees\"}}"
                    ),
                ));
            }
        }
        let get = |key: &str| -> Result<f64, Error> {
            layer.lookup::<_, Option<f64>>(key)?.ok_or_else(|| {
                Error::new(ruby.exception_arg_error(), format!("wind_layers[{i}] needs {key}"))
            })
        };
        out.push(ballistics_engine::wind_shear::WindLayer {
            altitude_m: get("height_feet")? * FEET_TO_METERS,
            speed_mps: get("speed_mph")? * MPH_TO_MPS,
            direction_deg: get("direction_degrees")?,
        });
    }
    Ok(out)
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
/// flies exactly as given, whatever its value and whatever the altitude, converted with the
/// exact inch of mercury (33.86388640341 hPa). A key left out takes the 59 °F / 1013.25 hPa
/// default, as the CLI's imperial `--temperature` / `--pressure` left out, and keeps the
/// engine's legacy rule: above 1 m of altitude the default becomes the ICAO standard air
/// there, as an omitted value always has. No `atmosphere` hash is the same as an empty one:
/// nothing is a reading, at sea level, 59 °F and 1013.25 hPa, 50 % humidity, in every
/// function. (0.52.0 flew 29.92 inHg, 1013.21 hPa, in `solve` and `calculate_zero_angle`, and
/// converted a typed inHg with the rounded 33.8639.)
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
    Ok((
        AtmosphericConditions {
            temperature: (temp_f - 32.0) * 5.0 / 9.0,
            pressure: pressure_inhg.map_or(STANDARD_PRESSURE_HPA, |p| p * INHG_TO_HPA),
            humidity: read("humidity_percent")?.unwrap_or(50.0),
            altitude: read("altitude_feet")?.unwrap_or(0.0) * FEET_TO_METERS,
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

/// Resolve `wind_shear_model`. A model the hash names, `"none"` included, is flown as named.
/// When the key is absent (or nil) the default follows the flag: `"power_law"` when
/// `enable_wind_shear` is set, `"none"` when it is not.
///
/// The omitted model used to default to `"none"` whatever the flag said. `TrajectorySolver`,
/// which every hash entry point here reaches, read that as the power law until engine
/// 0.49.0; from 0.49.0 it reads `"none"` as no shear, so without this default a hash that
/// only set the flag would silently lose the shear it has always had.
///
/// A model must be a name or alias the CLI's `--wind-shear-model` takes, in any letter case,
/// and flies as the model it names (`"Ekman"` and `"ekman-spiral"` as `"ekman_spiral"`);
/// anything else raises ArgumentError worded like the CLI's refusal. Before 0.52.0 the string
/// went to the solver as given, which knew only the lower-case snake names and the bare
/// aliases and flew anything else, a kebab-case alias or another letter case included, as the
/// power law.
fn resolve_wind_shear_model(h: &RHash, enable_wind_shear: bool) -> Result<String, Error> {
    match h.lookup::<_, Option<String>>("wind_shear_model")? {
        Some(model) => match WIND_SHEAR_MODELS
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&model))
        {
            Some((_, flies)) => Ok((*flies).to_string()),
            None => Err(Error::new(
                Ruby::get_with(*h).exception_arg_error(),
                format!(
                    "invalid value '{model}' for 'wind_shear_model' \
                     [possible values: none, logarithmic, power_law, ekman_spiral, custom_layers]"
                ),
            )),
        },
        None if enable_wind_shear => Ok(DEFAULT_WIND_SHEAR_MODEL.to_string()),
        None => Ok("none".to_string()),
    }
}

/// Refuse a plastic tip the engine cannot fly, by its one rule
/// (`stability::plastic_tip_length_refusal`), raising ArgumentError in this gem's words:
/// negative or not finite, at least as long as the bullet, or on a bullet with no length.
fn check_plastic_tip(ruby: &Ruby, tip_inches: f64, length_inches: f64) -> Result<(), Error> {
    match ballistics_engine::stability::plastic_tip_length_refusal(tip_inches, length_inches) {
        Some(reason) => Err(Error::new(
            ruby.exception_arg_error(),
            format!(
                "plastic_tip_length_inches = {tip_inches} in with bullet_length_inches = \
                 {length_inches} in: {reason}"
            ),
        )),
        None => Ok(()),
    }
}

/// Build a fully-populated BallisticInputs from an imperial Ruby hash (imperial -> SI).
/// Shared by solve, calculate_zero_angle, and monte_carlo.
///
/// `bc` and `drag_model` are both required: a `bc` without its `drag_model` raises
/// ArgumentError (0.51.1 read it as G7).
fn build_inputs(ruby: &magnus::Ruby, h: &RHash) -> Result<BallisticInputs, Error> {
    let bc: f64 = h.fetch("bc")?;
    let drag_model = match h.get("drag_model") {
        Some(v) if !v.is_nil() => drag_from_str(ruby, &String::try_convert(v)?)?,
        _ => {
            let shown = h.get("bc").map_or_else(|| bc.to_string(), |v| v.inspect());
            return Err(Error::new(
                ruby.exception_arg_error(),
                bc_without_drag_model("bc", &shown),
            ));
        }
    };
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

    let bullet_length_inches: f64 = h.fetch("bullet_length_inches")?;
    // The plastic tip, part of the bullet's whole length (Courtney & Miller 2012): refused by the
    // engine's one rule, in this hash's words, before any function flies or reports with it.
    let plastic_tip_length_inches = opt_f64(h, "plastic_tip_length_inches", 0.0)?;
    check_plastic_tip(ruby, plastic_tip_length_inches, bullet_length_inches)?;

    let bc_seg_data = extract_bc_segments_data(ruby, h)?;
    let enable_wind_shear = opt_bool(h, "enable_wind_shear", false)?;
    let wind_shear_model = resolve_wind_shear_model(h, enable_wind_shear)?;

    let mut inputs = BallisticInputs {
        bc_type: drag_model,
        bc_value: bc,
        bullet_diameter: bullet_diameter_inches * INCHES_TO_METERS,
        bullet_mass: bullet_weight_grains * GRAINS_TO_KG,
        bullet_length: bullet_length_inches * INCHES_TO_METERS,
        plastic_tip_length: plastic_tip_length_inches * INCHES_TO_METERS,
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
        wind_layers: extract_wind_layers(ruby, h)?,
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

    if let Some(why) = flag_refusal(&inputs) {
        return Err(Error::new(ruby.exception_arg_error(), why));
    }
    Ok(inputs)
}

/// Why a true/false key cannot fly with the rest of the hash, or None. Each is a key the engine
/// would accept and then skip without a word, which the CLI refuses from engine 0.53.0 (its
/// `trajectory --enable-coriolis` without `--latitude` and `--use-cluster-bc` beside BC
/// segments or a non-G7 BC exit 1). Through 0.52.0 this gem flew such a hash: no Coriolis, or
/// no cluster correction.
fn flag_refusal(inputs: &BallisticInputs) -> Option<String> {
    if inputs.enable_coriolis && inputs.latitude.is_none() {
        return Some(
            "enable_coriolis needs latitude_degrees: the Coriolis deflection follows from the \
             latitude, which has no default; add latitude_degrees (and shot_direction_degrees, \
             else the shot is taken as due north)"
                .to_string(),
        );
    }
    if inputs.use_cluster_bc {
        // The engine applies the cluster ladder only to a scalar BC: never beside a velocity
        // ladder (given, or estimated under use_bc_segments) or a Mach table.
        if inputs.use_bc_segments {
            return Some(
                "use_cluster_bc corrects a single BC for velocity, and use_bc_segments already \
                 varies the BC with velocity (bc_segments_data, or the ladder estimated from the \
                 bullet when none is given); drop use_cluster_bc or use_bc_segments"
                    .to_string(),
            );
        }
        if inputs.bc_segments.as_ref().is_some_and(|s| !s.is_empty()) {
            return Some(
                "use_cluster_bc corrects a single BC for velocity, and bc_segments already vary \
                 the BC with Mach; drop use_cluster_bc or bc_segments"
                    .to_string(),
            );
        }
        if inputs.bc_type != DragModel::G7 {
            return Some(format!(
                "use_cluster_bc corrects a G7 BC (its ladder is fitted against the G7 curve), \
                 and this load flies on {}; give the bullet's G7 BC with drag_model G7, or drop \
                 use_cluster_bc",
                inputs.bc_type
            ));
        }
    }
    None
}

/// The zero `auto_zero` flies: the rifle's zero on a level range, as the CLI's and the
/// browser terminal's `--auto-zero` solve it (MBA-1384). The shot's slope, cant and Coriolis
/// belong to the shot, not to the zero: the zero is solved with them off, then the shot flies
/// with them at that angle. (The engine's zero search levels slope and cant, and from engine
/// 0.52.0 it leaves Coriolis out too; before 0.52.0 Coriolis stayed on in the zero.) Returns the elevation angle and the azimuth bias a
/// horizontal zero offset adds.
fn level_range_zero(
    ruby: &Ruby,
    inputs: &BallisticInputs,
    wind: &WindConditions,
    atmosphere: &AtmosphericConditions,
    presence: StationAtmospherePresence,
) -> Result<(f64, f64), Error> {
    let zero_distance_m = inputs.target_distance;
    let mut level = inputs.clone();
    level.shooting_angle = 0.0;
    level.cant_angle = 0.0;
    // The engine's rule: Coriolis, bearing and (unless ekman_spiral reads it) the latitude
    // belong to the shot, not the zero.
    level.clear_shot_coriolis();
    // Zero on the line of sight, the same call `calculate_zero_angle` makes.
    let angle = calculate_zero_angle_with_station_presence(
        level,
        zero_distance_m,
        inputs.muzzle_height + inputs.sight_height,
        wind.clone(),
        atmosphere.clone(),
        presence,
    )
    .map_err(|e| {
        Error::new(
            ruby.exception_runtime_error(),
            format!(
                "Unable to find zero angle for zero distance {}: {}",
                zero_distance_m / YARDS_TO_METERS,
                engine_message(e)
            ),
        )
    })?;
    // A zero copied onto separate flight inputs carries the horizontal zero offsets in
    // azimuth (the elevation angle cannot); both are 0 unless set.
    Ok((angle, inputs.windage_zero_bias_rad(zero_distance_m)))
}

/// Calculate a trajectory from an imperial Ruby hash. Returns a Ruby hash.
///
/// `bc` comes with its `drag_model` (required: a BC is never flown without the model it was
/// published for). A key left out flies the CLI's `trajectory` default (README "API Reference"
/// lists each): the Miller twist, 1000 yd of range, 59 °F / 1013.25 hPa / 50 % air at sea level,
/// adaptive RK45. Two differ from the CLI and are kept: the bore sits at 0 with the ground
/// 100 m below it, so the flight never stops at the ground (the CLI's bore is 60 in up and the
/// flight stops at the ground unless `--ignore-ground-impact`), and the muzzle angle is flown
/// as given.
///
/// By default the stated `muzzle_angle_degrees` is flown as given (0 = a level bore) and
/// `zero_distance_yards` is not used to aim. With `"auto_zero" => true` and a muzzle angle of 0,
/// the angle that zeroes on the LINE OF SIGHT at `zero_distance_yards` is solved first (same
/// wind and atmosphere as the flight, as the CLI's `trajectory --auto-zero` does) and flown. A
/// non-zero `muzzle_angle_degrees` wins: it is flown as given and nothing is solved. The zero
/// is the rifle's zero on a level range (see `level_range_zero`): slope, cant and Coriolis are
/// off while it is solved, as in the CLI.
///
/// A key `solve` does not read is named in a warning (Kernel#warn), with the nearest key it
/// reads when one is within two edits.
///
/// Each point's `y` is the height on a scale where the muzzle sits at `muzzle_height` (0 by
/// default); `drop_inches` is the distance BELOW the line of sight (negative = above), the sign
/// of the engine's sampled drop.
/// The line of sight is horizontal at `muzzle_height + sight_height`.
fn solve_trajectory(ruby: &magnus::Ruby, h: RHash) -> Result<RHash, Error> {
    warn_unread(ruby, "solve", None, &h, &[SHOT_KEYS, SOLVE_KEYS], None)?;
    warn_unread_shot_parts(ruby, "solve", &h)?;
    let mut inputs = build_inputs(ruby, &h)?;
    let wind = build_wind(&h)?;
    let (atmosphere, presence) = build_atmosphere(&h)?;
    check_air(ruby, &atmosphere, presence)?;
    fly_in_air(&mut inputs, &atmosphere);
    let line_of_sight_m = inputs.muzzle_height + inputs.sight_height;

    if opt_bool(&h, "auto_zero", false)? && inputs.muzzle_angle == 0.0 {
        let (angle, bias) = level_range_zero(ruby, &inputs, &wind, &atmosphere, presence)?;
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
        .map_err(|e| Error::new(ruby.exception_runtime_error(), engine_message(e)))?;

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
        // The exact distances where the flight crosses the line of sight (engine 0.54.0),
        // ascending, which the sampled `Zero` flags mark the nearest sample to.
        out.aset(
            "line_of_sight_crossings_yards",
            result
                .line_of_sight_crossings_m
                .iter()
                .map(|m| m / YARDS_TO_METERS)
                .collect::<Vec<f64>>(),
        )?;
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
    // The least damped point (engine 0.53.0): positive means the flight crossed a band where
    // pitch damping destabilizes the bullet. This, not the minimum, is what a stability verdict
    // reads.
    if let Some(v) = result.max_pitch_damping {
        out.aset("max_pitch_damping", v)?;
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
///
/// It zeroes the shot in its `wind` and `atmosphere`, leaving out its slope, cant and
/// Coriolis as `auto_zero` does: the engine's zero search levels slope and cant and, from
/// engine 0.52.0, flies its trials without Coriolis (0.51.1 kept Coriolis on). It reads no
/// `muzzle_angle_degrees` (it solves the angle), no `wind_segments` (the zero is solved in the
/// constant `wind`, as `auto_zero`'s is) and no `max_range_yards`, `time_step_seconds` or
/// sampling keys; a key it does not read is named in a warning.
fn calculate_zero_angle(ruby: &magnus::Ruby, h: RHash) -> Result<RHash, Error> {
    warn_unread(ruby, "calculate_zero_angle", None, &h, &[SHOT_KEYS, ZERO_KEYS], None)?;
    warn_unread_shot_parts(ruby, "calculate_zero_angle", &h)?;
    let mut inputs = build_inputs(ruby, &h)?;
    let target_yd: f64 = h.fetch("target_distance_yards")?;
    let target_offset_in: f64 = h.lookup2("target_height_inches", 0.0)?;
    // The engine takes an ABSOLUTE height in the sight-line frame (bore at muzzle_height, line
    // of sight at muzzle_height + sight_height); the hash value is an offset from the line of sight.
    let target_height_m =
        inputs.muzzle_height + inputs.sight_height + target_offset_in * INCHES_TO_METERS;
    let wind = build_wind(&h)?;
    let (atmosphere, presence) = build_atmosphere(&h)?;
    check_air(ruby, &atmosphere, presence)?;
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
            format!(
                "Unable to find zero angle for target distance {target_yd}: {}",
                engine_message(e)
            ),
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
/// the ground at 0, 59 °F / 1013.25 hPa / 50 % at sea level. An `atmosphere` hash flies as it
/// does in `solve` (a left-out pressure is 1013.25 hPa in both); the shot's `wind` hash is the base
/// wind, as `base_wind_speed_mph` / `base_wind_direction_degrees` are (not both); `auto_zero`
/// flies the level-range zero `solve` flies. Before 0.52.0 all three were ignored.
/// `max_range_yards`, `time_step_seconds` and `wind_segments`, which the engine's Monte Carlo
/// cannot take, raise ArgumentError. Any other key it does not read is named in a warning.
///
/// The spreads left out are this binding's own, not the CLI's: num_simulations 1000 (the
/// CLI's too), velocity 0 fps (CLI 1.0), angle 0.001 rad (CLI 0.1 deg = 0.001745 rad),
/// azimuth 0.001 rad (CLI half the angle SD), BC 0.01 (the CLI's too), wind speed 0 mph
/// (CLI 1.0). hit_radius_inches 11.81 (0.3 m) is the CLI's `--target-radius` default.
fn monte_carlo(ruby: &magnus::Ruby, h: RHash) -> Result<RHash, Error> {
    let nested = h.lookup::<_, Option<RHash>>("base_inputs")?;
    let base = nested.unwrap_or(h);
    // A key the engine's Monte Carlo cannot fly raises before the unread-key warnings, which
    // would otherwise also call it ignored.
    for (key, why) in MONTE_CARLO_REFUSED {
        if given(&base, key) || given(&h, key) {
            return Err(Error::new(
                ruby.exception_arg_error(),
                format!("monte_carlo cannot take '{key}': {why}"),
            ));
        }
    }
    if nested.is_some() {
        warn_unread(
            ruby,
            "monte_carlo",
            None,
            &h,
            &[MONTE_CARLO_KEYS],
            Some((
                &[SHOT_KEYS, MONTE_CARLO_SHOT_KEYS],
                "with \"base_inputs\" given, the shot's keys go inside it",
            )),
        )?;
        warn_unread(
            ruby,
            "monte_carlo",
            Some("\"base_inputs\""),
            &base,
            &[SHOT_KEYS, MONTE_CARLO_SHOT_KEYS],
            Some((&[MONTE_CARLO_KEYS], "it belongs at the top level, beside \"base_inputs\"")),
        )?;
    } else {
        warn_unread(
            ruby,
            "monte_carlo",
            None,
            &h,
            &[SHOT_KEYS, MONTE_CARLO_SHOT_KEYS, MONTE_CARLO_KEYS],
            None,
        )?;
    }
    warn_unread_shot_parts(ruby, "monte_carlo", &base)?;
    let wind = if given(&base, "wind") {
        for key in ["base_wind_speed_mph", "base_wind_direction_degrees"] {
            if given(&h, key) {
                return Err(Error::new(
                    ruby.exception_arg_error(),
                    format!("monte_carlo takes the base wind as \"wind\" or as '{key}', not both"),
                ));
            }
        }
        build_wind(&base)?
    } else {
        WindConditions {
            speed: opt_f64(&h, "base_wind_speed_mph", 0.0)? * MPH_TO_MPS,
            direction: opt_f64(&h, "base_wind_direction_degrees", 0.0)? * DEGREES_TO_RADIANS,
            ..Default::default()
        }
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
    // The engine's Monte Carlo builds every trial's air from the inputs; the presence keeps a
    // reading at altitude a reading, as in `solve`.
    let (atmosphere, presence) = build_atmosphere(&base)?;
    check_air(ruby, &atmosphere, presence)?;
    fly_in_air(&mut inputs, &atmosphere);
    if opt_bool(&base, "auto_zero", false)? && inputs.muzzle_angle == 0.0 {
        let (angle, bias) = level_range_zero(ruby, &inputs, &wind, &atmosphere, presence)?;
        inputs.muzzle_angle = angle;
        inputs.azimuth_angle += bias;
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
        base_wind_speed: wind.speed,
        base_wind_direction: wind.direction,
        azimuth_std_dev: opt_f64(&h, "azimuth_std_dev_radians", 0.001)?,
    };

    // With no atmosphere hash (no reading) this is the engine's plain `run_monte_carlo`.
    let res = run_monte_carlo_with_station_presence(inputs, wind, params, 0.0, None, presence)
        .map_err(|e| Error::new(ruby.exception_runtime_error(), engine_message(e)))?;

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
    // Left out: the engine's (and the CLI's) 0.3 m, exactly.
    let radius_m = if h.get("hit_radius_inches").is_some() {
        opt_f64(&h, "hit_radius_inches", 0.0)? * INCHES_TO_METERS
    } else {
        DEFAULT_HIT_RADIUS_M
    };
    out.aset("hit_probability", res.hit_probability(radius_m))?;
    out.aset("dispersion", dispersion_hash(ruby, &res)?)?;
    out.aset("num_simulations", res.ranges.len())?;
    Ok(out)
}

/// The miss radii of the trials that reached the target plane, about their own mean point of
/// impact, as the CLI's `monte-carlo` prints them ("Radii about mean point of impact") and R's
/// `monte_carlo` returns them: the engine's `MonteCarloResults::target_plane_dispersion`, in
/// inches. nil when fewer than two trials reached the plane (the CLI's "N/A"). `n` counts the
/// arrivals only. The measured radii (`mean_radius_inches`, `r50_inches` to `r99_inches`) are the
/// sample's own; the Rayleigh ones fit a circular normal pattern to every shot. A measured radius
/// whose `measured_supported` entry is false has fewer than 10 shots beyond it, and the Rayleigh
/// figure is the better estimate of it (R50 needs 20 shots, R90 100, R95 200, R99 1000).
fn dispersion_hash(ruby: &Ruby, res: &MonteCarloResults) -> Result<Value, Error> {
    let Some(d) = res.target_plane_dispersion() else {
        return Ok(ruby.qnil().as_value());
    };
    let inches = |m: f64| m * METERS_TO_INCHES;
    let out = ruby.hash_new();
    out.aset("n", d.n)?;
    out.aset("center_lateral_inches", inches(d.center_x))?;
    out.aset("center_vertical_inches", inches(d.center_y))?;
    out.aset("mean_radius_inches", inches(d.mean_radius))?;
    out.aset("r50_inches", inches(d.r50))?;
    out.aset("r90_inches", inches(d.r90))?;
    out.aset("r95_inches", inches(d.r95))?;
    out.aset("r99_inches", inches(d.r99))?;
    out.aset("rayleigh_sigma_inches", inches(d.rayleigh_sigma))?;
    out.aset("rayleigh_sigma_lower_inches", inches(d.rayleigh_sigma_lower))?;
    out.aset("rayleigh_sigma_upper_inches", inches(d.rayleigh_sigma_upper))?;
    out.aset("sigma_confidence", d.sigma_confidence)?;
    out.aset("rayleigh_mean_radius_inches", inches(d.rayleigh_mean_radius))?;
    out.aset("rayleigh_r50_inches", inches(d.rayleigh_r50))?;
    out.aset("rayleigh_r90_inches", inches(d.rayleigh_r90))?;
    out.aset("rayleigh_r95_inches", inches(d.rayleigh_r95))?;
    out.aset("rayleigh_r99_inches", inches(d.rayleigh_r99))?;
    let supported = ruby.hash_new();
    for (name, p) in [("r50", 0.5), ("r90", 0.9), ("r95", 0.95), ("r99", 0.99)] {
        supported.aset(name, d.measured_is_supported(p))?;
    }
    out.aset("measured_supported", supported)?;
    Ok(out.as_value())
}

/// Keys `stability` reads (the Miller correction is dry, so no humidity).
const STABILITY_KEYS: &[&str] = &[
    "bullet_weight_grains", "bullet_diameter_inches", "bullet_length_inches",
    "plastic_tip_length_inches", "twist_rate_inches", "muzzle_velocity_fps", "atmosphere",
];
const STABILITY_ATMOSPHERE_KEYS: &[&str] = &["temperature_f", "pressure_inhg", "altitude_feet"];

/// The slowest twist, in inches per turn, at which `inputs` (its own twist ignored) reaches
/// `target_sg`, searched between 1 and 40 inches per turn: the CLI's `stability` bisection.
fn twist_for_sg(inputs: &BallisticInputs, atmo: (f64, f64, f64, f64), target_sg: f64) -> f64 {
    let (mut low, mut high) = (1.0_f64, 40.0_f64);
    loop {
        let mid = 0.5 * (low + high);
        if mid <= low || mid >= high {
            return mid;
        }
        let trial = BallisticInputs { twist_rate: mid, ..inputs.clone() };
        if ballistics_engine::stability::compute_stability_coefficient(&trial, atmo) > target_sg {
            low = mid;
        } else {
            high = mid;
        }
    }
}

/// The Miller stability factor of a bullet at a twist, as the CLI's `stability` computes it:
/// `{"bullet_weight_grains", "bullet_diameter_inches", "bullet_length_inches", "twist_rate_inches"}`
/// (all required; the length includes a plastic tip), `muzzle_velocity_fps` (2700, the CLI's),
/// `plastic_tip_length_inches` (0 = none: the Courtney & Miller correction takes the metal
/// length) and an `atmosphere` hash of `temperature_f`, `pressure_inhg` and `altitude_feet`
/// (a reading flies as given, a left-out one is the ICAO standard air at the altitude, as
/// `solve` flies it; humidity is not read, the correction is dry). Below 1120 ft/s the velocity
/// factor holds its 1120 ft/s value (Miller 2005). The tip is refused as in `solve`.
///
/// Returns `stability_factor` (unrounded), `status` ("Fully Stable" from Sg 1.5, "Marginally
/// Stable" from 1.0, else "UNSTABLE"), `min_twist_sg_1_5_inches`, `min_twist_sg_1_0_inches`
/// and the inputs echoed (`twist_rate_inches`, `bullet_length_inches`,
/// `plastic_tip_length_inches`, `muzzle_velocity_fps`).
fn stability(ruby: &magnus::Ruby, h: RHash) -> Result<RHash, Error> {
    warn_unread(ruby, "stability", None, &h, &[STABILITY_KEYS], None)?;
    if let Some(Some(a)) = h.get("atmosphere").map(RHash::from_value) {
        warn_unread(ruby, "stability", Some("\"atmosphere\""), &a, &[STABILITY_ATMOSPHERE_KEYS], None)?;
    }
    let weight_grains: f64 = h.fetch("bullet_weight_grains")?;
    let diameter_inches: f64 = h.fetch("bullet_diameter_inches")?;
    let length_inches: f64 = h.fetch("bullet_length_inches")?;
    let twist_inches: f64 = h.fetch("twist_rate_inches")?;
    let velocity_fps = opt_f64(&h, "muzzle_velocity_fps", 2700.0)?;
    let tip_inches = opt_f64(&h, "plastic_tip_length_inches", 0.0)?;
    check_plastic_tip(ruby, tip_inches, length_inches)?;
    let (atmosphere, presence) = build_atmosphere(&h)?;
    // The correction is dry: the air is checked dry, as the CLI checks it.
    let dry = AtmosphericConditions { humidity: 0.0, ..atmosphere.clone() };
    check_air(ruby, &dry, presence)?;
    let (temperature_c, pressure_hpa) = ballistics_engine::resolve_station_conditions_with_presence(
        atmosphere.temperature,
        atmosphere.pressure,
        atmosphere.altitude,
        ballistics_engine::atmosphere::PressureReferenceMode::Absolute,
        presence,
    );
    let inputs = BallisticInputs {
        bullet_mass: weight_grains * GRAINS_TO_KG,
        bullet_diameter: diameter_inches * INCHES_TO_METERS,
        bullet_length: length_inches * INCHES_TO_METERS,
        plastic_tip_length: tip_inches * INCHES_TO_METERS,
        muzzle_velocity: velocity_fps * FPS_TO_MPS,
        twist_rate: twist_inches,
        ..Default::default()
    };
    let atmo = (atmosphere.altitude, temperature_c, pressure_hpa, 1.0);
    let sg = ballistics_engine::stability::compute_stability_coefficient(&inputs, atmo);
    let status = if sg >= 1.5 {
        "Fully Stable"
    } else if sg >= 1.0 {
        "Marginally Stable"
    } else {
        "UNSTABLE"
    };
    let out = ruby.hash_new();
    out.aset("stability_factor", sg)?;
    out.aset("status", status)?;
    out.aset("min_twist_sg_1_5_inches", twist_for_sg(&inputs, atmo, 1.5))?;
    out.aset("min_twist_sg_1_0_inches", twist_for_sg(&inputs, atmo, 1.0))?;
    out.aset("twist_rate_inches", twist_inches)?;
    out.aset("bullet_length_inches", length_inches)?;
    out.aset("plastic_tip_length_inches", tip_inches)?;
    out.aset("muzzle_velocity_fps", velocity_fps)?;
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
/// `enable_wind_shear` / `wind_shear_model` pair, which since 0.52.0 takes the CLI's names
/// and aliases, in any letter case, and refuses anything else).
///
/// Failures are IN BAND: the bridge is `catch_unwind`-guarded, never panics, and
/// reports every error as `{"ok":false,"error":{...}}` inside the returned JSON.
/// So this raises nothing and parses nothing — the caller owns the envelope and
/// decides whether to `JSON.parse` it.
///
///     env = { api_version: 1, command: "meta.version", request: {} }
///     JSON.parse(BallisticsEngine.bridge_call(JSON.generate(env)))
///     # => {"ok"=>true, "api_version"=>1, "engine_version"=>"0.36.3", ...}
///
/// One request is refused here, before the engine sees it: a `card.*` request with a
/// `ballistic_coefficient` and no `drag_model`, which the engine's card service flies as G7 so
/// stored card requests reprint. A BC is never flown without the drag model the caller named, so
/// it comes back as an in-band `invalid_request` error, the bridge's own shape.
fn bridge_call(request_json: String) -> String {
    card_bc_refusal(&request_json)
        .unwrap_or_else(|| ballistics_engine::bridge::bridge_call(&request_json))
}

/// The card commands, whose request reads an omitted `drag_model` as G7.
const CARD_COMMANDS: &[&str] = &["card.come_ups", "card.range_table", "card.wind", "card.pdf"];

/// The in-band refusal of a card request that gives a BC without its drag model, or None to let
/// the engine answer (any other command, an envelope it will refuse itself, a request with a
/// drag model, or one with no BC, which the engine refuses for the missing field).
fn card_bc_refusal(request_json: &str) -> Option<String> {
    use serde_json::{json, Value as Json};
    let envelope: Json = serde_json::from_str(request_json).ok()?;
    if envelope.get("api_version")?.as_u64()? != 1 {
        return None;
    }
    if !CARD_COMMANDS.contains(&envelope.get("command")?.as_str()?) {
        return None;
    }
    let request = envelope.get("request")?.as_object()?;
    if request.get("drag_model").is_some_and(|v| !v.is_null()) {
        return None;
    }
    let bc = request.get("ballistic_coefficient").filter(|v| !v.is_null())?;
    // A card command this build does not compile (card.pdf needs the engine's `pdf` feature)
    // gets the engine's own unknown-command answer.
    let caps: Json = serde_json::from_str(&ballistics_engine::bridge::bridge_call(
        r#"{"api_version":1,"command":"meta.capabilities","request":{}}"#,
    ))
    .ok()?;
    let command = envelope.get("command")?;
    if !caps.pointer("/result/commands")?.as_array()?.contains(command) {
        return None;
    }
    Some(
        json!({
            "ok": false,
            "api_version": 1,
            "engine_version": caps.get("engine_version")?,
            "error": {
                "code": "invalid_request",
                "message": bc_without_drag_model("ballistic_coefficient", &bc.to_string()),
            },
        })
        .to_string(),
    )
}

#[magnus::init]
fn init(ruby: &magnus::Ruby) -> Result<(), Error> {
    let module = ruby.define_module("BallisticsEngine")?;
    module.define_module_function("solve", function!(solve_trajectory, 1))?;
    module.define_module_function("calculate_zero_angle", function!(calculate_zero_angle, 1))?;
    module.define_module_function("monte_carlo", function!(monte_carlo, 1))?;
    module.define_module_function("stability", function!(stability, 1))?;
    module.define_module_function("bridge_call", function!(bridge_call, 1))?;
    Ok(())
}
