# frozen_string_literal: true
#
# An input the binding accepts must never be answered silently wrong: a value it cannot read
# raises, a key a function cannot honour raises, and a key a function does not read is named in
# a warning. CLI numbers come from `ballistics <command> -v 2700 -b 0.475 -m 168 -d 0.308`
# (0.52, commit 5e80c41), a 168 gr .308 at 2700 fps with the CLI's 2 in sight height. Numbers
# 0.53.0 moved are re-baselined from the 0.53.0 CLI (0.52.0's beside them): an omitted pressure
# is 1013.25 hPa, not 29.92 inHg, and the drag kernels convert m/s to fps with the exact
# 1 / 0.3048.

require "ballistics_engine"
require "stringio"

failures = 0
def check(cond, msg)
  puts(cond ? "ok:   #{msg}" : "FAIL: #{msg}")
  cond ? 0 : 1
end

def close?(a, b, tol)
  !a.nil? && (a - b).abs <= tol
end

# The warnings Kernel#warn writes while the block runs, and the block's value or error.
def capture_warnings
  old = $stderr
  $stderr = StringIO.new
  value = begin
    yield
  rescue StandardError => e
    e
  end
  [$stderr.string, value]
ensure
  $stderr = old
end

def raises?(klass, text = nil)
  yield
  false
rescue klass => e
  text.nil? || e.message == text || e.message.include?(text)
end

def at(points, yd, key)
  points.each_cons(2) do |a, b|
    next unless a["x"] <= yd && yd <= b["x"]
    return a[key] + (yd - a["x"]) / (b["x"] - a["x"]) * (b[key] - a[key])
  end
  nil
end

LOAD = {
  "bc" => 0.475, "bullet_weight_grains" => 168.0, "muzzle_velocity_fps" => 2700.0,
  "bullet_diameter_inches" => 0.308, "bullet_length_inches" => 1.2,
  "sight_height_inches" => 2.0, "zero_distance_yards" => 100.0, "drag_model" => "G1"
}.freeze
# The CLI's `--ignore-ground-impact` flight: the bore 60 in up, no ground stop.
CLI_FLIGHT = LOAD.merge("muzzle_height_inches" => 60.0, "ground_threshold_yards" => -1e9).freeze
# Every spread at 0, so each Monte Carlo trial is the same shot: the CLI's
# `monte-carlo --velocity-std 0 --angle-std 0 --bc-std 0 --wind-std 0`.
STILL = { "num_simulations" => 3, "velocity_std_dev_fps" => 0.0, "angle_std_dev_radians" => 0.0,
          "bc_std_dev" => 0.0, "wind_speed_std_dev_mph" => 0.0, "azimuth_std_dev_radians" => 0.0 }.freeze

# 1. wind_shear_model takes the CLI's names and aliases (`WindShearModelArg`: power-law, powerlaw
#    and exponential for power_law; ekman-spiral and ekman for ekman_spiral; custom-layers and
#    custom for custom_layers), in any letter case, and flies each as the model it names.
#    Anything else raises with the CLI's wording (`trajectory --wind-shear-model foo`: invalid
#    value 'foo' for '--wind-shear-model <WIND_SHEAR_MODEL>' [possible values: none,
#    logarithmic, power_law, ekman_spiral, custom_layers]). Before 0.52.0 the name went to the
#    solver as given, which flew a kebab-case alias, another letter case or a typo as the power
#    law. A shot lofted 5 degrees climbs to where the models differ. Engine 0.52.0 flies
#    ekman_spiral (needs latitude_degrees at least 5 degrees from the equator) and custom_layers
#    (needs wind_layers); section 1b pins both against the CLI.
shear = CLI_FLIGHT.merge("enable_wind_shear" => true, "wind" => { "speed_mph" => 10.0, "direction_degrees" => 90.0 })
lofted = shear.merge("muzzle_angle_degrees" => 5.0, "max_range_yards" => 3000.0)
drift = ->(m) { BallisticsEngine.solve(lofted.merge("wind_shear_model" => m))["points"].last["z"] }
canon = %w[none logarithmic power_law].to_h { |m| [m, drift.(m)] }
failures += check(canon["logarithmic"] != canon["power_law"] && canon["power_law"] != canon["none"],
                  "the lofted shot tells logarithmic, power_law and none apart (#{canon.values.map { |z| (z * 36).round(3) }.inspect} in)")
{ "power_law" => %w[power-law powerlaw exponential POWER_LAW Power-Law PowerLaw Exponential],
  "logarithmic" => %w[Logarithmic LOGARITHMIC],
  "none" => %w[None NONE] }.each do |model, names|
  names.each do |m|
    got = begin
      drift.(m)
    rescue StandardError => e
      e.message[0, 40]
    end
    failures += check(got == canon[model], "wind_shear_model #{m.inspect} flies as #{model.inspect} (#{got.inspect})")
  end
end
# Aliases of the two newer models read as the model they name (a latitude and layers supplied).
LAYERS_1 = [{ "height_feet" => 100.0, "speed_mph" => 10.0, "direction_degrees" => 90.0 }].freeze
{ "ekman_spiral" => %w[ekman_spiral ekman-spiral ekman EKMAN_SPIRAL Ekman Ekman-Spiral],
  "custom_layers" => %w[custom_layers custom-layers custom Custom_Layers CUSTOM] }.each do |model, names|
  extra = model == "ekman_spiral" ? { "latitude_degrees" => 45.0 } : { "wind_layers" => LAYERS_1, "wind" => nil }
  base = CLI_FLIGHT.merge("enable_wind_shear" => true, "muzzle_angle_degrees" => 5.0, "max_range_yards" => 3000.0).merge(extra).compact
  want = BallisticsEngine.solve(base.merge("wind_shear_model" => model))["points"].last["z"]
  names.each do |m|
    got = begin
      BallisticsEngine.solve(base.merge("wind_shear_model" => m))["points"].last["z"]
    rescue StandardError => e
      e.message[0, 60]
    end
    failures += check(got == want, "wind_shear_model #{m.inspect} flies as #{model.inspect} (#{got.inspect})")
  end
end
off = BallisticsEngine.solve(CLI_FLIGHT.merge("wind_shear_model" => "Ekman"))["points"].last["z"]
failures += check(off == BallisticsEngine.solve(CLI_FLIGHT)["points"].last["z"],
                  "with enable_wind_shear off, an Ekman name is taken and flies no shear")
["power_lw", "log", "power law", "ekman spiral", "custom_layer", "exp", ""].each do |m|
  want = "invalid value '#{m}' for 'wind_shear_model' [possible values: none, logarithmic, power_law, ekman_spiral, custom_layers]"
  failures += check(raises?(ArgumentError, want) { BallisticsEngine.solve(shear.merge("wind_shear_model" => m)) },
                    "wind_shear_model #{m.inspect} raises ArgumentError as the CLI refuses it")
end
failures += check(raises?(ArgumentError, "invalid value 'power_lw'") {
  BallisticsEngine.calculate_zero_angle(shear.merge("wind_shear_model" => "power_lw", "target_distance_yards" => 100.0))
}, "calculate_zero_angle refuses a typo'd wind_shear_model too")
failures += check(raises?(ArgumentError, "invalid value 'power_lw'") {
  BallisticsEngine.monte_carlo(shear.merge(STILL, "wind_shear_model" => "power_lw"))
}, "monte_carlo refuses a typo'd wind_shear_model too")
failures += check(!raises?(StandardError) {
  BallisticsEngine.calculate_zero_angle(shear.merge("wind_shear_model" => "Power-Law", "target_distance_yards" => 100.0))
  BallisticsEngine.monte_carlo(shear.merge(STILL, "wind_shear_model" => "LOGARITHMIC"))
}, "calculate_zero_angle and monte_carlo take the aliases too")

# 1b. ekman_spiral and custom_layers are flown (engine 0.52.0). Oracle: the CLI at engine 0.53.0,
#     `trajectory -v 2700 -b 0.475 -m 168 -d 0.308 --angle A --max-range N --wind-speed 10
#     --wind-direction D --ignore-ground-impact --enable-wind-shear --wind-shear-model M` (the
#     layers with `--wind-layer SPEED:ANGLE:HEIGHT` in place of the wind). 0.52.0's, which 0.53.0
#     moved in the fourth decimal: logarithmic -4.6824, crosswind at latitude 45 -29.9140, one
#     layer -4.4077, two layers -6.4038.
def lateral(extra, angle, yards, wind_dir = 90.0)
  req = CLI_FLIGHT.merge("enable_wind_shear" => true, "muzzle_angle_degrees" => angle,
                         "max_range_yards" => yards * 1.02).merge(extra)
  req["wind"] = { "speed_mph" => 10.0, "direction_degrees" => wind_dir } if wind_dir
  at(BallisticsEngine.solve(req)["points"], yards, "z")
end
log2 = lateral({ "wind_shear_model" => "logarithmic" }, 2.0, 1200)
failures += check(close?(log2, -4.6827, 1e-3), "2 degree shot, logarithmic is the CLI's -4.6827 yd (#{log2.round(4)})")
[45.0, -45.0].each do |lat|
  e = lateral({ "wind_shear_model" => "ekman_spiral", "latitude_degrees" => lat }, 2.0, 1200)
  failures += check(e == log2, "flat shot: ekman_spiral at #{lat} equals logarithmic exactly (#{e.round(4)})")
end
head = ->(extra) { lateral(extra, 10.0, 2500, 0.0) }
n = head.({ "wind_shear_model" => "ekman_spiral", "latitude_degrees" => 45.0 })
so = head.({ "wind_shear_model" => "ekman_spiral", "latitude_degrees" => -45.0 })
lg = head.({ "wind_shear_model" => "logarithmic" })
failures += check(close?(lg, 0.0, 1e-6), "lofted headwind: logarithmic lateral is 0 (#{lg})")
failures += check(close?(n, -1.2951, 2e-3), "lofted headwind, latitude 45: the CLI's -1.2951 yd, veering (#{n.round(4)})")
failures += check(close?(so, 1.2951, 2e-3), "lofted headwind, latitude -45: the CLI's +1.2951 yd, backing (#{so.round(4)})")
cn = lateral({ "wind_shear_model" => "ekman_spiral", "latitude_degrees" => 45.0 }, 10.0, 2500)
failures += check(close?(cn, -29.9151, 5e-3), "lofted crosswind, latitude 45: the CLI's -29.9151 yd (#{cn.round(4)})")
[[{}, "needs the latitude"], [{ "latitude_degrees" => 3.0 }, "at least 5 degrees"],
 [{ "latitude_degrees" => -3.0 }, "at least 5 degrees"]].each do |kw, frag|
  failures += check(raises?(RuntimeError, frag) { lateral({ "wind_shear_model" => "ekman_spiral" }.merge(kw), 2.0, 1200) },
                    "ekman_spiral #{kw.empty? ? 'without a latitude' : kw.inspect} raises the engine's message")
end
custom = ->(layers, wind_dir = nil, angle = 2.0) {
  lateral({ "wind_shear_model" => "custom_layers", "wind_layers" => layers }, angle, 1200, wind_dir)
}
one = custom.([{ "height_feet" => 110.0, "speed_mph" => 10.0, "direction_degrees" => 90.0 }])
const = lateral({ "enable_wind_shear" => false }, 2.0, 1200)
failures += check(close?(one, const, 1e-6) && close?(one, -4.4080, 1e-3), "one layer equals a constant 10 mph wind, the CLI's -4.4080 yd (#{one.round(4)}, constant #{const.round(4)}, diff #{(one - const).abs})")
two = custom.([{ "height_feet" => 0.0, "speed_mph" => 10.0, "direction_degrees" => 90.0 },
               { "height_feet" => 100.0, "speed_mph" => 20.0, "direction_degrees" => 90.0 }])
failures += check(close?(two, -6.4041, 2e-3), "two layers (10 mph at 0 ft, 20 mph at 100 ft): the CLI's -6.4041 yd (#{two.round(4)})")
failures += check(raises?(RuntimeError, "entered wind") { custom.(LAYERS_1, 90.0) }, "layers plus a wind are refused")
failures += check(raises?(RuntimeError, "needs at least one wind layer") { lateral({ "wind_shear_model" => "custom_layers" }, 2.0, 1200) },
                  "custom_layers without layers is refused")
failures += check(raises?(RuntimeError, "not custom_layers") {
  lateral({ "wind_shear_model" => "power_law", "wind_layers" => LAYERS_1 }, 2.0, 1200, nil)
}, "layers without the model are refused")
failures += check(raises?(ArgumentError, "unknown key 'speed'") {
  custom.([{ "height_feet" => 0.0, "speed" => 10.0, "direction_degrees" => 90.0 }])
}, "a layer with an unknown key is refused")
failures += check(raises?(ArgumentError, "invalid value 'bogus'") { lateral({ "wind_shear_model" => "bogus" }, 2.0, 1200) },
                  "an unknown model name is refused")
failures += check(close?(BallisticsEngine.calculate_zero_angle(CLI_FLIGHT.merge("enable_wind_shear" => true, "wind_shear_model" => "ekman_spiral",
                                                                           "latitude_degrees" => 45.0, "target_distance_yards" => 100.0))["zero_angle_radians"],
                         BallisticsEngine.calculate_zero_angle(CLI_FLIGHT.merge("target_distance_yards" => 100.0))["zero_angle_radians"], 1e-9),
                  "calculate_zero_angle with ekman_spiral keeps the latitude the model needs (no refusal)")

# 2. drag_model typos raise (the parser is the CLI's; cli_defaults.rb pins the nine models).
["G 7", "G7 ", "G77", "g71"].each do |m|
  failures += check(raises?(ArgumentError, "invalid value '#{m}' for 'drag_model'") { BallisticsEngine.solve(LOAD.merge("drag_model" => m)) },
                    "drag_model #{m.inspect} raises ArgumentError")
end

# 3. A boolean key takes true or false; nil is the default. Before, Ruby truthiness: "false",
#    0 and "no" flew as true, and nil as false (so "use_rk4" => nil flew Euler).
level = BallisticsEngine.solve(CLI_FLIGHT)["points"].last["y"]
["false", "true", 0, 1, "no", :false].each do |v|
  failures += check(raises?(ArgumentError, "invalid value #{v.inspect} for 'auto_zero' [possible values: true, false]") {
    BallisticsEngine.solve(CLI_FLIGHT.merge("auto_zero" => v))
  }, "auto_zero => #{v.inspect} raises ArgumentError")
end
failures += check(raises?(ArgumentError, "for 'use_powder_sensitivity'") { BallisticsEngine.solve(LOAD.merge("use_powder_sensitivity" => "false")) },
                  "use_powder_sensitivity => \"false\" raises ArgumentError")
failures += check(raises?(ArgumentError, "for 'enable_coriolis'") { BallisticsEngine.calculate_zero_angle(LOAD.merge("enable_coriolis" => 0, "target_distance_yards" => 100.0)) },
                  "calculate_zero_angle: enable_coriolis => 0 raises ArgumentError")
failures += check(raises?(ArgumentError, "for 'auto_zero'") { BallisticsEngine.monte_carlo(LOAD.merge(STILL, "auto_zero" => "yes")) },
                  "monte_carlo: auto_zero => \"yes\" raises ArgumentError")
failures += check(BallisticsEngine.solve(CLI_FLIGHT.merge("auto_zero" => nil))["points"].last["y"] == level,
                  "auto_zero => nil is the default, a level bore")
plain = BallisticsEngine.solve(CLI_FLIGHT)
failures += check(BallisticsEngine.solve(CLI_FLIGHT.merge("use_rk4" => nil, "use_adaptive_rk45" => nil, "is_right_twist" => nil)) == plain,
                  "use_rk4, use_adaptive_rk45 and is_right_twist => nil fly the defaults (RK45, right twist)")
failures += check(BallisticsEngine.solve(CLI_FLIGHT.merge("use_rk4" => true, "is_right_twist" => false, "use_enhanced_spin_drift" => true))["points"].last["z"] < 0,
                  "is_right_twist => false still flies a left twist")

# 4. A key a function does not read is named in a warning, with the nearest key it reads when
#    one is within two edits. A misspelled optional key used to fly the default in silence.
out, r = capture_warnings { BallisticsEngine.solve(LOAD.merge("twist_rate_inchs" => 8.0)) }
failures += check(out.include?('BallisticsEngine.solve ignores key "twist_rate_inchs" (did you mean "twist_rate_inches"?)') && r.is_a?(Hash),
                  "solve warns about \"twist_rate_inchs\" and names \"twist_rate_inches\" (#{out.strip})")
out, r = capture_warnings { BallisticsEngine.solve(LOAD.merge("muzzle_velocty_fps" => 2800.0).reject { |k, _| k == "muzzle_velocity_fps" }) }
failures += check(out.include?('ignores key "muzzle_velocty_fps" (did you mean "muzzle_velocity_fps"?)') && r.is_a?(KeyError),
                  "a misspelled required key warns with the right name, then raises KeyError")
out, = capture_warnings { BallisticsEngine.solve(LOAD.merge("atmosphere" => { "temprature_f" => 95.0 })) }
failures += check(out.include?('BallisticsEngine.solve ignores key "temprature_f" in "atmosphere" (did you mean "temperature_f"?)'),
                  "a misspelled atmosphere key warns (#{out.strip})")
out, = capture_warnings { BallisticsEngine.solve(LOAD.merge("wind" => { "speed_mph" => 5.0, "direction" => 90.0 })) }
failures += check(out.include?('ignores key "direction" in "wind"'), "a wind key it does not read warns (#{out.strip})")
out, = capture_warnings {
  BallisticsEngine.solve(LOAD.merge("use_bc_segments" => true, "bc_segments_data" => [{ "velocity_min_fps" => 0.0, "velocity_max_fps" => 5000.0, "bc" => 0.475, "bc_valu" => 1.0 }]))
}
failures += check(out.include?('ignores key "bc_valu" in "bc_segments_data" entry 0 (did you mean "bc_value"?)'),
                  "a bc_segments_data entry key warns (#{out.strip})")
out, = capture_warnings { BallisticsEngine.solve(LOAD.merge(drag_model: "G7")) }
failures += check(out.include?('BallisticsEngine.solve ignores key :drag_model (keys are strings: did you mean "drag_model"?)'),
                  "a Symbol key warns and names the String key (#{out.strip})")
out, = capture_warnings { BallisticsEngine.solve(LOAD.merge("colour" => "red")) }
failures += check(out.strip == 'BallisticsEngine.solve ignores key "colour"', "a key near none warns without a guess (#{out.strip})")
out, = capture_warnings { BallisticsEngine.calculate_zero_angle(LOAD.merge("target_distance_yards" => 300.0, "max_range_yards" => 500.0, "muzzle_angle_degrees" => 1.0)) }
failures += check(out.include?('calculate_zero_angle ignores key "max_range_yards"') && out.include?('calculate_zero_angle ignores key "muzzle_angle_degrees"'),
                  "calculate_zero_angle warns about solve's keys it does not read")
out, = capture_warnings { BallisticsEngine.solve(LOAD.merge("num_simulations" => 10, "target_distance_yards" => 300.0)) }
failures += check(out.include?('solve ignores key "num_simulations"') && out.include?('solve ignores key "target_distance_yards"'),
                  "solve warns about monte_carlo's and calculate_zero_angle's keys")
out, = capture_warnings { BallisticsEngine.monte_carlo(STILL.merge("base_inputs" => LOAD, "bc" => 0.3)) }
failures += check(out.include?(%(monte_carlo ignores key "bc" (with "base_inputs" given, the shot's keys go inside it))),
                  "monte_carlo warns about a shot key beside base_inputs (#{out.strip})")
out, = capture_warnings { BallisticsEngine.monte_carlo(STILL.merge("base_inputs" => LOAD.merge("num_simulations" => 9))) }
failures += check(out.include?(%(monte_carlo ignores key "num_simulations" in "base_inputs" (it belongs at the top level, beside "base_inputs"))),
                  "monte_carlo warns about a spread inside base_inputs (#{out.strip})")
out, = capture_warnings { BallisticsEngine.monte_carlo(LOAD.merge(STILL, "enable_trajectory_sampling" => true)) }
failures += check(out.include?('monte_carlo ignores key "enable_trajectory_sampling"'), "monte_carlo warns about a sampling key")
out, = capture_warnings do
  BallisticsEngine.solve(LOAD.merge("auto_zero" => true, "atmosphere" => { "temperature_f" => 50.0 }, "wind" => { "speed_mph" => 3.0 }))
  BallisticsEngine.calculate_zero_angle(LOAD.merge("target_distance_yards" => 200.0))
  BallisticsEngine.monte_carlo(LOAD.merge(STILL, "target_distance_yards" => 300.0))
end
failures += check(out.empty?, "the keys each function reads draw no warning (#{out.strip})")

# 5. monte_carlo flies the `atmosphere` and `wind` it is given. The CLI's `monte-carlo` takes
#    --humidity and --wind-speed / --wind-direction (not temperature, pressure or altitude):
#    --humidity 90: mean range 405.2684624309862 m at 584.8908108752695 m/s;
#    --wind-speed 10 --wind-direction 0: 404.61549831423355 m at 582.6005799727342 m/s; with
#    neither, 405.17227001958867 m at 584.4921794056793 m/s. (0.52.0: 405.2684594876749 m at
#    584.8907986841717 m/s, 404.6154953340794 m at 582.6005676744414 m/s and 405.17226707132073 m
#    at 584.4921671994197 m/s.) Before 0.52.0 both hashes were ignored.
def mc_m(h)
  mc = BallisticsEngine.monte_carlo(LOAD.merge(STILL).merge(h))
  [mc["ranges_yards"].first * 0.9144, mc["impact_velocities_fps"].first * 0.3048]
end
{ { "atmosphere" => { "humidity_percent" => 90.0 } } => [405.2684624309862, 584.8908108752695, "--humidity 90"],
  { "wind" => { "speed_mph" => 10.0, "direction_degrees" => 0.0 } } => [404.61549831423355, 582.6005799727342, "--wind-speed 10 --wind-direction 0"],
  { "base_wind_speed_mph" => 10.0, "base_wind_direction_degrees" => 0.0 } => [404.61549831423355, 582.6005799727342, "--wind-speed 10 --wind-direction 0"] }.each do |x, (rng, vel, flags)|
  m, v = mc_m(x)
  failures += check(close?(m, rng, 1e-9) && close?(v, vel, 1e-9), "monte_carlo #{x.keys.join(' + ')} flies the CLI's #{flags} (#{m} m, #{v} m/s)")
end
#    Temperature, pressure and altitude have no CLI monte-carlo flag; a trial flies what
#    `solve` flies with the same geometry (the bore 1.5 m up, the ground at 0), to the last bit.
air = { "atmosphere" => { "temperature_f" => 95.0, "pressure_inhg" => 25.0, "altitude_feet" => 5000.0 } }
m_air, = mc_m(air)
s_air = BallisticsEngine.solve(LOAD.merge(air, "muzzle_height_inches" => 1.5 / 0.0254, "ground_threshold_yards" => 0.0, "max_range_yards" => 3000.0))
failures += check(close?(m_air, s_air["max_range_yards"] * 0.9144, 1e-9) && (m_air - 405.17227001958867).abs > 1.0,
                  "monte_carlo flies a 95 F / 25 inHg / 5000 ft atmosphere as solve does (#{m_air} m vs #{s_air['max_range_yards'] * 0.9144} m)")
m_none, = mc_m({})
m_empty, = mc_m("atmosphere" => {})
failures += check(m_none == m_empty && close?(m_none, 405.17227001958867, 1e-9),
                  "monte_carlo with an empty atmosphere is the CLI's 1013.25 hPa air, the same as none")
failures += check(raises?(ArgumentError, %(monte_carlo takes the base wind as "wind" or as 'base_wind_speed_mph', not both)) {
  mc_m("wind" => { "speed_mph" => 5.0 }, "base_wind_speed_mph" => 5.0)
}, "monte_carlo refuses a wind given twice")
#    auto_zero flies the zero solve's auto_zero flies (it was ignored: a level bore).
zr = BallisticsEngine.calculate_zero_angle(LOAD.merge("target_distance_yards" => 100.0, "muzzle_height_inches" => 1.5 / 0.0254,
                                                      "ground_threshold_yards" => 0.0))["zero_angle_degrees"]
m_az, = mc_m("auto_zero" => true)
m_ang, = mc_m("muzzle_angle_degrees" => zr)
failures += check(m_az == m_ang && m_az > 450.0, "monte_carlo auto_zero flies the 100 yd zero (#{m_az} m, a level bore lands at 405.17 m)")
#    Keys solve reads that the engine's Monte Carlo cannot take are refused, not ignored.
{ "max_range_yards" => 500.0, "time_step_seconds" => 0.0005, "wind_segments" => [[5.0, 90.0, 1000.0]] }.each do |k, v|
  failures += check(raises?(ArgumentError, "monte_carlo cannot take '#{k}'") { mc_m(k => v) }, "monte_carlo refuses #{k}")
  failures += check(raises?(ArgumentError, "monte_carlo cannot take '#{k}'") {
    BallisticsEngine.monte_carlo(STILL.merge("base_inputs" => LOAD.merge(k => v)))
  }, "monte_carlo refuses #{k} inside base_inputs")
end

# 6. auto_zero solves the rifle's zero on a level range, as the CLI: Coriolis (and slope and
#    cant) off for the zero, on for the shot. `trajectory --auto-zero 100 --ignore-ground-impact`
#    heights at 300 / 600 yd, yards (lateral in brackets):
#    --enable-coriolis --latitude 45 --shot-direction 90: 1.3534717232031148 (0.005557667606762866)
#      / -0.8627524062519157 (0.02413010710024839). Before 0.52.0, the zero kept Coriolis on.
#    --shooting-angle 20: 1.3892342558657238 / -0.6934202786313239 (the engine's zero search
#      already levelled the slope: a regression pin).
#    0.52.0: 1.3534764698790709 (0.005557649027882152) / -0.8627013274657735 (0.024129934438969908),
#    and 1.3892387313008088 / -0.6933721253056887.
#    The two sides integrate the same points, so the tolerance only absorbs a last-bit difference.
cor = BallisticsEngine.solve(CLI_FLIGHT.merge("auto_zero" => true, "enable_coriolis" => true, "latitude_degrees" => 45.0,
                                              "shot_direction_degrees" => 90.0))["points"]
[[300.0, 1.3534717232031148, 0.005557667606762866], [600.0, -0.8627524062519157, 0.02413010710024839]].each do |yd, y, z|
  failures += check(close?(at(cor, yd, "y"), y, 1e-12) && close?(at(cor, yd, "z"), z, 1e-12),
                    "Coriolis auto_zero: height at #{yd.to_i} yd is the CLI's (#{at(cor, yd, 'y')} yd, lateral #{at(cor, yd, 'z')})")
end
inc = BallisticsEngine.solve(CLI_FLIGHT.merge("auto_zero" => true, "shooting_angle_degrees" => 20.0))["points"]
[[300.0, 1.3892342558657238], [600.0, -0.6934202786313239]].each do |yd, y|
  failures += check(close?(at(inc, yd, "y"), y, 1e-12), "20 degree uphill auto_zero: height at #{yd.to_i} yd is the CLI's (#{at(inc, yd, 'y')} yd)")
end

puts(failures.zero? ? "\nALL CHECKS PASSED" : "\n#{failures} CHECK(S) FAILED")
exit(failures.zero? ? 0 : 1)
