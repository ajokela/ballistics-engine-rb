# frozen_string_literal: true
#
# Engine 0.53.0 as this gem's callers meet it. Every pinned number is the 0.53.0 CLI's on the
# same load, run as noted, or the engine CHANGELOG's own: `ballistics <command> -v V -b BC -m M
# -d D` with the CLI's 2 in sight height; a bore 60 in above the ground with no ground stop
# (`muzzle_height_inches` 60, `ground_threshold_yards` -1e9) is the CLI's
# `--ignore-ground-impact` flight.

require "json"
require "ballistics_engine"

failures = 0
def check(cond, msg)
  puts(cond ? "ok:   #{msg}" : "FAIL: #{msg}")
  cond ? 0 : 1
end

def close?(a, b, tol)
  !a.nil? && (a - b).abs <= tol
end

def error_of
  yield
  nil
rescue StandardError => e
  e
end

FLIGHT = { "bullet_length_inches" => 1.2, "sight_height_inches" => 2.0, "zero_distance_yards" => 100.0,
           "muzzle_height_inches" => 60.0, "ground_threshold_yards" => -1e9 }.freeze
LOAD = FLIGHT.merge("bc" => 0.475, "drag_model" => "G1", "bullet_weight_grains" => 168.0,
                    "muzzle_velocity_fps" => 2700.0, "bullet_diameter_inches" => 0.308).freeze
STILL = { "num_simulations" => 3, "velocity_std_dev_fps" => 0.0, "angle_std_dev_radians" => 0.0,
          "bc_std_dev" => 0.0, "wind_speed_std_dev_mph" => 0.0, "azimuth_std_dev_radians" => 0.0 }.freeze
HPA_PER_INHG = 33.86388640341
STANDARD_INHG = 1013.25 / HPA_PER_INHG

# 1. An omitted pressure is the ICAO 1013.25 hPa, as the CLI's imperial --pressure left out. The
#    engine CHANGELOG's shot, 175 gr G7 0.262 at 2650 fps with a 60 in bore, reaches 1000 yd at
#    1202.2025350209005 fps (`trajectory -v 2650 -b 0.262 --drag-model g7 -m 175 -d 0.308
#    --ignore-ground-impact`), the metric run's speed to the bit; 0.52.0 flew 29.92 inHg there
#    and reached 1202.2505967611962 fps. A typed 29.92 inHg now converts with the exact inch of
#    mercury: 1202.251135670344 fps (`--pressure 29.92`).
shot = FLIGHT.merge("bc" => 0.262, "drag_model" => "G7", "bullet_weight_grains" => 175.0,
                    "muzzle_velocity_fps" => 2650.0, "bullet_diameter_inches" => 0.308)
v = BallisticsEngine.solve(shot)["impact_velocity_fps"]
failures += check(close?(v, 1202.2025350209005, 1e-9), "omitted pressure: 1000 yd at the CLI's 1202.2025350209005 fps (#{v})")
v = BallisticsEngine.solve(shot.merge("atmosphere" => { "pressure_inhg" => 29.92 }))["impact_velocity_fps"]
failures += check(close?(v, 1202.251135670344, 1e-9), "typed 29.92 inHg: 1000 yd at the CLI's 1202.251135670344 fps (#{v})")
standard = { "atmosphere" => { "pressure_inhg" => STANDARD_INHG } }
failures += check(BallisticsEngine.solve(shot) == BallisticsEngine.solve(shot.merge(standard)),
                  "solve: an omitted pressure is a typed 1013.25 hPa to the bit")
zero = ->(h) { BallisticsEngine.calculate_zero_angle(h.merge("target_distance_yards" => 600.0))["zero_angle_radians"] }
failures += check(zero.(shot) == zero.(shot.merge(standard)), "calculate_zero_angle: an omitted pressure is a typed 1013.25 hPa")
mc = ->(h) { BallisticsEngine.monte_carlo(h.merge(STILL).reject { |k, _| k.start_with?("muzzle_height", "ground_") }) }
failures += check(mc.(shot)["ranges_yards"] == mc.(shot.merge(standard))["ranges_yards"],
                  "monte_carlo: an omitted pressure is a typed 1013.25 hPa")

# 2. The sampled trajectory's ZeroCrossing flag marks the sample nearest each crossing of the line
#    of sight. `trajectory -v 2700 -b 0.475 -m 168 -d 0.308 --auto-zero 200 --sample-trajectory
#    --sample-interval 91.44 --max-range 500 -o json` flags 100 yd (zero_crossing, apex) and
#    200 yd (zero_crossing); 0.52.0 flagged 300 yd, 8.19 in low, and not 200 yd. The drops are
#    the CLI's sampled_trajectory rows.
sampled = BallisticsEngine.solve(LOAD.merge("auto_zero" => true, "zero_distance_yards" => 200.0, "max_range_yards" => 500.0,
                                            "enable_trajectory_sampling" => true, "sample_interval_yards" => 100.0))["sampled_points"]
cli_drops = [1.9999999999999984, -1.7609179532378874, -0.00013297355755436524, 8.185189458240856,
             23.88306787367338, 48.40340777421848]
failures += check(sampled.map { |s| s["distance_yards"].round(6) } == [0.0, 100.0, 200.0, 300.0, 400.0, 500.0],
                  "samples every 100 yd from 0 to 500 (#{sampled.map { |s| s['distance_yards'].round(3) }.inspect})")
# Engine 0.54.0 flags the sample nearest each EXACT crossing (37.30 yd and 200.00 yd: the CLI prints
# `Line-of-sight crossings (exact): 37.30 yd, 200.00 yd`): 0 yd (zero), 100 yd (apex only) and 200 yd
# (zero). 0.53.0 flagged 100 yd (zero, apex) and 200 yd.
failures += check(sampled.map { |s| s["flags"] } == [["ZeroCrossing"], ["Apex"], ["ZeroCrossing"], [], [], []],
                  "ZeroCrossing marks 0 and 200 yd, the samples nearest the exact crossings (#{sampled.map { |s| s['flags'] }.inspect})")
failures += check(sampled.map { |s| s["drop_inches"] }.zip(cli_drops).all? { |got, want| close?(got, want, 1e-9) },
                  "the sampled drops are the CLI's (#{sampled.map { |s| s['drop_inches'].round(4) }.inspect})")

# 3. use_bc_segments without a ladder flies the ladder the engine estimates from the bullet, in
#    every function. The engine CHANGELOG's bullet, 140 gr .264 G7 0.326 at 2710 fps:
#    `trajectory -v 2710 -b 0.326 --drag-model g7 -m 140 -d 0.264 --max-range 500
#    --ignore-ground-impact --use-bc-segments` reaches 500 yd at 2044.814438975092 fps, and at
#    2051.2022322981047 fps without the flag. 0.52.0's solve flew the scalar BC with the flag on.
#    With `--auto-zero 300` the zero is 0.13677863624300735 deg (0.13669120982163122 without).
creed = FLIGHT.merge("bc" => 0.326, "drag_model" => "G7", "bullet_weight_grains" => 140.0,
                     "muzzle_velocity_fps" => 2710.0, "bullet_diameter_inches" => 0.264, "max_range_yards" => 500.0)
ladder = creed.merge("use_bc_segments" => true)
v = BallisticsEngine.solve(ladder)["impact_velocity_fps"]
failures += check(close?(v, 2044.814438975092, 1e-9), "solve flies the estimated ladder: the CLI's 2044.814438975092 fps (#{v})")
v = BallisticsEngine.solve(creed)["impact_velocity_fps"]
failures += check(close?(v, 2051.2022322981047, 1e-9), "without use_bc_segments, the scalar BC: the CLI's 2051.2022322981047 fps (#{v})")
z = BallisticsEngine.calculate_zero_angle(ladder.reject { |k, _| k == "max_range_yards" }.merge("target_distance_yards" => 300.0))["zero_angle_degrees"]
failures += check(close?(z, 0.13677863624300735, 1e-13), "calculate_zero_angle flies the estimated ladder: the CLI's 0.13677863624300735 deg (#{z})")
# monte_carlo (the CLI's has no --use-bc-segments): every trial flies what solve flies with the
# same geometry, the bore 1.5 m up and the ground at 0, ladder and all.
mc_geom = { "muzzle_height_inches" => 1.5 / 0.0254, "ground_threshold_yards" => 0.0 }
mc_ladder = BallisticsEngine.monte_carlo(ladder.reject { |k, _| %w[max_range_yards muzzle_height_inches ground_threshold_yards].include?(k) }
                                               .merge(STILL))["ranges_yards"].first
solve_ladder = BallisticsEngine.solve(ladder.merge(mc_geom, "max_range_yards" => 3000.0))["max_range_yards"]
mc_scalar = BallisticsEngine.monte_carlo(creed.reject { |k, _| %w[max_range_yards muzzle_height_inches ground_threshold_yards].include?(k) }
                                              .merge(STILL))["ranges_yards"].first
failures += check(close?(mc_ladder, solve_ladder, 1e-9) && (mc_ladder - mc_scalar).abs > 0.1,
                  "monte_carlo flies the estimated ladder, as solve does (#{mc_ladder} yd; scalar #{mc_scalar} yd)")

# 4. A key the engine would skip without a word is refused, as the CLI refuses it from 0.53.0.
coriolis = "enable_coriolis needs latitude_degrees: the Coriolis deflection follows from the latitude, which has no " \
           "default; add latitude_degrees (and shot_direction_degrees, else the shot is taken as due north)"
{ "solve" => -> { BallisticsEngine.solve(LOAD.merge("enable_coriolis" => true)) },
  "calculate_zero_angle" => -> { BallisticsEngine.calculate_zero_angle(LOAD.merge("enable_coriolis" => true, "target_distance_yards" => 300.0)) },
  "monte_carlo" => -> { BallisticsEngine.monte_carlo(LOAD.merge(STILL, "enable_coriolis" => true)) } }.each do |name, call|
  e = error_of(&call)
  failures += check(e.is_a?(ArgumentError) && e.message == coriolis,
                    "#{name}: enable_coriolis without latitude_degrees raises ArgumentError (#{e&.message.to_s[0, 60]})")
end
east = BallisticsEngine.solve(LOAD.merge("enable_coriolis" => true, "latitude_degrees" => 45.0, "shot_direction_degrees" => 90.0))
failures += check(east["points"].last["y"] != BallisticsEngine.solve(LOAD)["points"].last["y"],
                  "enable_coriolis with latitude_degrees flies Coriolis")
cluster = {
  "G1" => [LOAD.merge("use_cluster_bc" => true),
           "use_cluster_bc corrects a G7 BC (its ladder is fitted against the G7 curve), and this load flies on G1; " \
           "give the bullet's G7 BC with drag_model G7, or drop use_cluster_bc"],
  "use_bc_segments" => [LOAD.merge("drag_model" => "G7", "use_cluster_bc" => true, "use_bc_segments" => true),
                        "use_cluster_bc corrects a single BC for velocity, and use_bc_segments already varies the BC with " \
                        "velocity (bc_segments_data, or the ladder estimated from the bullet when none is given); drop " \
                        "use_cluster_bc or use_bc_segments"],
  "bc_segments" => [LOAD.merge("drag_model" => "G7", "use_cluster_bc" => true, "bc_segments" => [[0.5, 0.45], [3.0, 0.475]]),
                    "use_cluster_bc corrects a single BC for velocity, and bc_segments already vary the BC with Mach; drop " \
                    "use_cluster_bc or bc_segments"]
}
cluster.each do |name, (h, want)|
  [["solve", -> { BallisticsEngine.solve(h) }],
   ["calculate_zero_angle", -> { BallisticsEngine.calculate_zero_angle(h.merge("target_distance_yards" => 300.0)) }],
   ["monte_carlo", -> { BallisticsEngine.monte_carlo(h.merge(STILL)) }]].each do |fn, call|
    e = error_of(&call)
    failures += check(e.is_a?(ArgumentError) && e.message == want, "#{fn}: use_cluster_bc with #{name} raises ArgumentError (#{e&.message.to_s[0, 50]})")
  end
end
# A single G7 BC it corrects as before: `trajectory --drag-model g7 --ignore-ground-impact
# --use-cluster-bc` reaches 1000 yd at 1823.416472196332 fps.
g7c = BallisticsEngine.solve(LOAD.merge("drag_model" => "G7", "use_cluster_bc" => true))["impact_velocity_fps"]
failures += check(close?(g7c, 1823.416472196332, 1e-9), "use_cluster_bc with a G7 BC flies the CLI's 1823.416472196332 fps (#{g7c})")

# 5. A flight carried above the modelled atmosphere (84 km) is a trajectory failure naming its
#    speeds in this gem's units, the CLI's imperial words: `trajectory -v 2700 -b 0.462 -m 168
#    -d 0.308 --wind-speed 1e300 --max-range 1000 --angle 30` (engine tests/flight_above_atmosphere.rs).
#    0.52.0 blamed the temperature: "temperature_c = 15: the air aloft would fall below absolute
#    zero: ... (check the temperature and its unit)".
gale = LOAD.merge("bc" => 0.462, "muzzle_angle_degrees" => 30.0, "wind" => { "speed_mph" => 1e300 })
above = "trajectory failed: at a muzzle velocity of 2700.0 fps and a wind of 1.000e300 mph the flight leaves the modelled " \
        "atmosphere, which ends 275591 ft above mean sea level (check the muzzle velocity, the wind and their units)"
e = error_of { BallisticsEngine.solve(gale) }
failures += check(e.is_a?(RuntimeError) && e.message == above, "solve: a flight above the atmosphere names its speeds (#{e&.message})")
e = error_of { BallisticsEngine.monte_carlo(gale.merge(STILL)) }
failures += check(e.is_a?(RuntimeError) && e.message == above, "monte_carlo: the same refusal")
e = error_of { BallisticsEngine.calculate_zero_angle(gale.reject { |k, _| k == "muzzle_angle_degrees" }.merge("target_distance_yards" => 300.0)) }
failures += check(e.is_a?(RuntimeError) && e.message == "Unable to find zero angle for target distance 300: #{above}",
                  "calculate_zero_angle: the same refusal, after its own prefix")

def bridge(cmd, req) = JSON.parse(BallisticsEngine.bridge_call(JSON.generate("api_version" => 1, "command" => cmd, "request" => req)))
# The bridge's solve-json says solve_failed, in SI (0.52.0: invalid_value at
# $.atmosphere.temperature_k).
doc = { "schema_version" => 1,
        "projectile" => { "mass_kg" => 0.01134, "diameter_m" => 0.00782, "drag_model" => "G7", "ballistic_coefficient" => 0.243 },
        "rifle" => { "muzzle_velocity_mps" => 823.0, "sight_height_m" => 0.05 },
        "shot" => { "max_range_m" => 1000.0, "muzzle_angle_rad" => 0.0 }, "atmosphere" => {},
        "wind" => { "speed_mps" => 1e300, "direction_from_rad" => 1.5707963267948966 },
        "solver" => { "method" => "rk4", "time_step_s" => 0.001 }, "effects" => {}, "sampling" => { "interval_m" => 100.0 } }
r = bridge("solve", doc)
err = r.dig("error", "details", "error") || r["error"]
failures += check(r["ok"] == false && err["code"] == "solve_failed" &&
                  err["message"].to_s.include?("at a muzzle velocity of 823.0 m/s and a wind of 1.000e300 m/s the flight leaves the modelled atmosphere"),
                  "bridge solve: a flight above the atmosphere is solve_failed (#{err.to_json[0, 120]})")

# 6. solve-json and the card requests read a drag model in any case.
calm = doc.merge("wind" => {})
upper = bridge("solve", calm)
lower = bridge("solve", calm.merge("projectile" => calm["projectile"].merge("drag_model" => "g7")))
failures += check(upper["ok"] && lower["ok"] && upper["result"]["samples"] == lower["result"]["samples"],
                  "bridge solve reads \"g7\" as \"G7\" (#{lower.dig('error', 'message').to_s[0, 60]})")
card = { "muzzle_velocity" => 2700.0, "ballistic_coefficient" => 0.475, "mass" => 168.0, "diameter" => 0.308,
         "zero_distance" => 100.0, "start" => 100.0, "end" => 1000.0, "step" => 100.0 }
upper = bridge("card.range_table", card.merge("drag_model" => "G7"))
lower = bridge("card.range_table", card.merge("drag_model" => "g7"))
failures += check(upper["ok"] && upper["result"]["rows"] == lower["result"]["rows"],
                  "card.range_table reads \"G7\" as \"g7\" (#{upper.dig('error', 'message').to_s[0, 60]})")

# 7. max_pitch_damping, the least damped point (positive: the flight crossed a band where pitch
#    damping destabilizes the bullet). `trajectory --ignore-ground-impact --enable-pitch-damping
#    -o json`: min_pitch_damping -5.0, max_pitch_damping 1.9770642305568413.
pd = BallisticsEngine.solve(LOAD.merge("enable_pitch_damping" => true))
failures += check(pd["min_pitch_damping"] == -5.0 && close?(pd["max_pitch_damping"], 1.9770642305568413, 1e-12),
                  "solve returns the CLI's min and max pitch damping (#{pd['min_pitch_damping']}, #{pd['max_pitch_damping']})")
failures += check(!BallisticsEngine.solve(LOAD).key?("max_pitch_damping"), "max_pitch_damping is absent without enable_pitch_damping")

puts(failures.zero? ? "\nALL CHECKS PASSED" : "\n#{failures} CHECK(S) FAILED")
exit(failures.zero? ? 0 : 1)
