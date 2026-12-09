# frozen_string_literal: true
#
# CI smoke test for the installed gem (the rb-sys extension compiled against the
# crates.io `ballistics-engine` dependency). Exercises the current hash-based
# BallisticsEngine.solve API and the directional Coriolis exposure.

require "json"
require "ballistics_engine"

failures = 0
def check(cond, msg)
  if cond
    puts "ok:   #{msg}"
    0
  else
    puts "FAIL: #{msg}"
    1
  end
end

base = {
  "bc" => 0.5,
  "bullet_weight_grains" => 168.0,
  "muzzle_velocity_fps" => 2650.0,
  "bullet_diameter_inches" => 0.308,
  "bullet_length_inches" => 1.2,
  "sight_height_inches" => 1.5,
  "zero_distance_yards" => 1000.0,
  "drag_model" => "G7"
}

# 1. Basic solve returns a usable trajectory.
r = BallisticsEngine.solve(base)
failures += check(r["points"].is_a?(Array) && !r["points"].empty?, "solve returns trajectory points")
failures += check(r["impact_velocity_fps"].to_f > 0.0, "impact velocity is positive")
failures += check(r["max_range_yards"].to_f > 0.0, "max range is positive")

# 2. Directional Coriolis (Eotvos): an east shot lifts above a west shot at equal range.
def final_vertical(dir, base)
  BallisticsEngine.solve(
    base.merge("enable_coriolis" => true, "latitude_degrees" => 45.0, "shot_direction_degrees" => dir)
  )["points"].last["y"]
end
east = final_vertical(90.0, base)
west = final_vertical(270.0, base)
failures += check(east != west, "shot_direction changes Coriolis (east != west)")
failures += check(east > west, "Coriolis Eotvos sign: east (#{east.round(4)}) higher than west (#{west.round(4)})")

# 3. Manual velocity:BC segments (a full-flight low BC forces more drag than flat 0.5).
flat = BallisticsEngine.solve(base)
seg = BallisticsEngine.solve(
  base.merge(
    "use_bc_segments" => true,
    "bc_segments_data" => [{ "velocity_min_fps" => 100.0, "velocity_max_fps" => 4000.0, "bc" => 0.2 }]
  )
)
failures += check(seg["impact_velocity_fps"].to_f < flat["impact_velocity_fps"].to_f - 10.0,
                  "bc_segments 0.2 lowers impact velocity vs flat 0.5 " \
                  "(#{seg['impact_velocity_fps'].round(1)} < #{flat['impact_velocity_fps'].round(1)})")

# 4. Segmented wind produces lateral drift.
no_wind_z = flat["points"].last["z"]
seg_wind_z = BallisticsEngine.solve(
  base.merge("wind_segments" => [[10.0, 90.0, 500.0], [20.0, 90.0, 1000.0]])
)["points"].last["z"]
failures += check(seg_wind_z != no_wind_z, "wind_segments produce lateral drift (z #{seg_wind_z.round(2)} != #{no_wind_z.round(2)})")

# 5. calculate_zero_angle returns a small positive launch angle.
za = BallisticsEngine.calculate_zero_angle(base.merge("target_distance_yards" => 100.0))
failures += check(za["zero_angle_radians"].to_f > 0.0 && za["zero_angle_degrees"].to_f < 1.0,
                  "zero angle is a small positive angle (#{za['zero_angle_degrees'].round(4)} deg)")

# 6. Monte Carlo returns the requested number of shots and a valid hit probability.
mc = BallisticsEngine.monte_carlo(
  base.merge("num_simulations" => 200, "velocity_std_dev_fps" => 10.0, "target_distance_yards" => 1000.0)
)
failures += check(mc["ranges_yards"].is_a?(Array) && mc["ranges_yards"].length == 200, "monte_carlo returns 200 ranges")
failures += check((0.0..1.0).cover?(mc["hit_probability"].to_f), "hit_probability in [0,1] (#{mc['hit_probability']})")
failures += check(mc["impact_velocities_fps"].all? { |v| v.to_f > 0.0 }, "all monte_carlo impact velocities positive")

# 7. Trajectory sampling populates sampled_points.
sp = BallisticsEngine.solve(base.merge("enable_trajectory_sampling" => true, "sample_interval_yards" => 100.0))
failures += check(sp["sampled_points"].is_a?(Array) && !sp["sampled_points"].empty?,
                  "sampled_points populated when sampling enabled (#{sp['sampled_points']&.length} samples)")

# 8. An omitted wind_shear_model follows enable_wind_shear: "power_law" when shear is on
# (the CLI's default model), "none" when it is off; a model the hash names, "none"
# included, is kept. A lofted shot, because the boundary layer floors at 1.0 near the
# ground, so flat fire reads the same with and without shear. Windage is compared at a
# fixed range so the checks do not depend on where the trajectory ends.
lofted = base.merge(
  "muzzle_angle_degrees" => 3.0,
  "max_range_yards" => 2000.0,
  "wind" => { "speed_mph" => 10.0, "direction_degrees" => 90.0 }
)
def windage_at_1500(hash)
  BallisticsEngine.solve(hash)["points"].find { |p| p["x"] >= 1500.0 }["z"]
end
shear_off = windage_at_1500(lofted)
shear_on_omitted = windage_at_1500(lofted.merge("enable_wind_shear" => true))
shear_on_nil = windage_at_1500(lofted.merge("enable_wind_shear" => true, "wind_shear_model" => nil))
shear_on_power_law = windage_at_1500(lofted.merge("enable_wind_shear" => true, "wind_shear_model" => "power_law"))
shear_off_omitted = windage_at_1500(lofted.merge("enable_wind_shear" => false))
failures += check(shear_on_omitted == shear_on_power_law,
                  "enable_wind_shear with the model omitted applies the power law " \
                  "(#{shear_on_omitted.round(5)} == #{shear_on_power_law.round(5)} yd)")
failures += check(shear_on_omitted != shear_off,
                  "the power law changes lofted windage (#{shear_on_omitted.round(5)} != #{shear_off.round(5)} yd)")
failures += check(shear_on_nil == shear_on_power_law, "a nil wind_shear_model reads as omitted")
failures += check(shear_off_omitted == shear_off, "enable_wind_shear false with the model omitted applies no shear")

# An explicit "none" is passed through unchanged. Only engine 0.49.0 and later read it as
# no shear in TrajectorySolver (earlier engines fell back to the power law), so the
# physics check waits for that engine.
engine_version = JSON.parse(BallisticsEngine.bridge_call(
  JSON.generate("api_version" => 1, "command" => "meta.version", "request" => {})
))["engine_version"]
if Gem::Version.new(engine_version) >= Gem::Version.new("0.49.0")
  shear_on_none = windage_at_1500(lofted.merge("enable_wind_shear" => true, "wind_shear_model" => "none"))
  failures += check(shear_on_none == shear_off,
                    "enable_wind_shear with an explicit \"none\" applies no shear " \
                    "(#{shear_on_none.round(5)} == #{shear_off.round(5)} yd)")
else
  puts "skip: explicit \"none\" check needs engine 0.49.0 or later (this build links #{engine_version})"
end

# Zero on the line of sight: a target height of 0 (the default) is the line of sight, as in the
# CLI's `ballistics zero` (0.51.0: G1 1.1688232421875002 mrad, G7 1.13677978515625 mrad, and
# 1.5533447265625002 mrad for G7 with a +1.5 in offset). The bore line is one sight height lower.
zero_load = {
  "bc" => 0.262,
  "bullet_weight_grains" => 175.0,
  "muzzle_velocity_fps" => 2650.0,
  "bullet_diameter_inches" => 0.308,
  "bullet_length_inches" => 1.2,
  "sight_height_inches" => 1.5,
  "zero_distance_yards" => 100.0,
  "target_distance_yards" => 100.0
}
{ "G1" => [1.1688232421875002e-3, 0.06696863877414103],
  "G7" => [1.13677978515625e-3, 0.06513268392524159] }.each do |model, (rad, deg)|
  z = BallisticsEngine.calculate_zero_angle(zero_load.merge("drag_model" => model))
  failures += check((z["zero_angle_radians"] - rad).abs < 1e-9,
                    "zero #{model} default zeroes on the line of sight (#{z['zero_angle_radians']} rad)")
  failures += check((z["zero_angle_degrees"] - deg).abs < 1e-7,
                    "zero #{model} degrees (#{z['zero_angle_degrees']})")
end
up = BallisticsEngine.calculate_zero_angle(
  zero_load.merge("drag_model" => "G7", "target_height_inches" => 1.5)
)["zero_angle_radians"]
failures += check((up - 1.5533447265625002e-3).abs < 1e-9 && up > 1.13677978515625e-3,
                  "zero G7 with a +1.5 in offset is steeper (#{up} rad)")

# auto_zero: zero on the LINE OF SIGHT at zero_distance_yards, then fly. The CLI numbers are
# `ballistics trajectory -v 2650 -b BC -m 175 -d 0.308 --sight-height 1.5 --drag-model G
# --auto-zero 100 --max-range 700 --full --ignore-ground-impact -o json` (0.51.0, empty HOME):
# inches below the line of sight at 300 / 600 yd. `drop_inches` is that distance (positive =
# below); `y` stays the height relative to the bore.
def drop_at(points, x_yd)
  k = points.index { |pt| pt["x"] >= x_yd }
  k = [[k - 1, 0].max, points.size - 3].min
  three = points[k, 3]
  three.each_index.sum do |i|
    term = three[i]["drop_inches"]
    three.each_index { |j| term *= (x_yd - three[j]["x"]) / (three[i]["x"] - three[j]["x"]) unless j == i }
    term
  end
end

def y_in_at(points, x_yd)
  k = points.index { |pt| pt["x"] >= x_yd }
  a, b = points[k - 1], points[k]
  (a["y"] + (x_yd - a["x"]) / (b["x"] - a["x"]) * (b["y"] - a["y"])) * 36.0
end

fly = { "bullet_weight_grains" => 175.0, "muzzle_velocity_fps" => 2650.0,
        "bullet_diameter_inches" => 0.308, "bullet_length_inches" => 1.2,
        "sight_height_inches" => 1.5, "zero_distance_yards" => 100.0, "max_range_yards" => 700.0 }
# Default-flight y (inches, bore frame) at 100 / 300 / 600 yd: the CLI's `trajectory -v 2650
# -b BC -m 175 -d 0.308 --bullet-length 1.2 --sight-height 1.5 --drag-model G --max-range 700
# --bore-height 0 --ignore-ground-impact --full -o json` (0.53.0), to the bit. With no atmosphere
# hash 0.53.0 flies the CLI's omitted imperial pressure, the ICAO 1013.25 hPa, exactly the air of
# a typed 1013.25 hPa (1013.25 / 33.86388640341 inHg). 0.52.0 flew 29.92 inHg (1013.21 hPa) with
# the rounded m/s to fps: G7 -2.592168721885326, -25.60855352656278, -119.87047863605216 and G1
# -2.5958746177448533, -25.72555089231951, -121.1408573812787.
v0530_y = { "G7" => [-2.592173624053044, -25.60871125461281, -119.87215899904405],
            "G1" => [-2.595879676131623, -25.725714003561045, -121.14259888967298] }
standard_air = { "pressure_inhg" => 1013.25 / 33.86388640341 }
{ ["G7", 0.262] => [14.8259, 96.8052], ["G1", 0.505] => [14.9266, 98.0452] }.each do |(model, bc), cli|
  load = fly.merge("drag_model" => model, "bc" => bc)
  off = BallisticsEngine.solve(load)
  on = BallisticsEngine.solve(load.merge("auto_zero" => true))

  p = off["points"][40]
  failures += check((p["drop_inches"] - (1.5 - p["y"] * 36.0)).abs < 1e-9,
                    "#{model} drop_inches = sight height - y")
  failures += check(off == BallisticsEngine.solve(load.merge("auto_zero" => false)) &&
                    off["points"].map { |pt| pt["y"] } ==
                      BallisticsEngine.solve(load.merge("muzzle_angle_degrees" => 0.0))["points"].map { |pt| pt["y"] },
                    "#{model} without auto_zero the flight is the level bore it was")
  failures += check(BallisticsEngine.solve(load.merge("atmosphere" => standard_air))["points"] == off["points"],
                    "#{model} no atmosphere hash flies a typed 1013.25 hPa to the bit")
  [100.0, 300.0, 600.0].each_with_index do |x, i|
    failures += check((y_in_at(off["points"], x) - v0530_y[model][i]).abs < 1e-6,
                      "#{model} default flight y at #{x.to_i} yd is the CLI's (#{v0530_y[model][i].round(4)} in)")
  end
  failures += check(drop_at(on["points"], 100.0).abs < 0.01,
                    "#{model} auto_zero: drop at the 100 yd zero is #{drop_at(on['points'], 100.0).round(4)} in")
  failures += check((y_in_at(on["points"], 100.0) - 1.5).abs < 0.01,
                    "#{model} auto_zero: y at 100 yd is the sight height above the bore")
  [300.0, 600.0].zip(cli).each do |x, want|
    got = drop_at(on["points"], x)
    failures += check((got - want).abs < 0.01,
                      "#{model} auto_zero: drop at #{x.to_i} yd #{got.round(4)} in matches the CLI's --auto-zero 100 (#{want})")
  end

  # auto_zero flies the angle calculate_zero_angle returns.
  z = BallisticsEngine.calculate_zero_angle(load.merge("target_distance_yards" => 100.0))["zero_angle_degrees"]
  explicit = BallisticsEngine.solve(load.merge("muzzle_angle_degrees" => z))
  failures += check(explicit["points"].map { |pt| pt["y"] } == on["points"].map { |pt| pt["y"] },
                    "#{model} auto_zero flies the calculate_zero_angle angle")

  # A muzzle angle that was given wins over auto_zero.
  given = load.merge("muzzle_angle_degrees" => 0.2)
  failures += check(BallisticsEngine.solve(given.merge("auto_zero" => true))["points"].map { |pt| pt["y"] } ==
                    BallisticsEngine.solve(given)["points"].map { |pt| pt["y"] },
                    "#{model} auto_zero with a muzzle angle given flies the given angle")
end

# The line of sight moves with a raised muzzle, and the zero is solved in the flight's own air.
raised = BallisticsEngine.solve(fly.merge("drag_model" => "G7", "bc" => 0.262, "muzzle_height_inches" => 60.0,
                                          "auto_zero" => true))
failures += check(drop_at(raised["points"], 100.0).abs < 0.01,
                  "auto_zero with a 60 in muzzle height: drop at 100 yd is #{drop_at(raised['points'], 100.0).round(4)} in")
thin = BallisticsEngine.solve(fly.merge(
  "drag_model" => "G7", "bc" => 0.262, "auto_zero" => true,
  "wind" => { "speed_mph" => 10.0, "direction_degrees" => 90.0 },
  "atmosphere" => { "temperature_f" => 20.0, "pressure_inhg" => 24.0, "humidity_percent" => 30.0,
                    "altitude_feet" => 5000.0 }
))
failures += check(drop_at(thin["points"], 100.0).abs < 0.02,
                  "auto_zero in 20 F / 24 inHg air with a crosswind: drop at 100 yd is #{drop_at(thin['points'], 100.0).round(4)} in")

puts(failures.zero? ? "\nALL CHECKS PASSED" : "\n#{failures} CHECK(S) FAILED")
exit(failures.zero? ? 0 : 1)
