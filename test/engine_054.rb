# frozen_string_literal: true
#
# The 0.54.0 gem: a refusal of the shot's air worded in the hash's own units, the Monte Carlo's
# miss radii, and a warning for a name another surface uses that no key here reads.

require "ballistics_engine"
require "stringio"

failures = 0
def check(cond, msg)
  puts(cond ? "ok:   #{msg}" : "FAIL: #{msg}")
  cond ? 0 : 1
end

def error_of
  yield
  nil
rescue StandardError => e
  e
end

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

SHOT = { "bc" => 0.462, "drag_model" => "G7", "bullet_weight_grains" => 168.0,
         "muzzle_velocity_fps" => 2700.0, "bullet_diameter_inches" => 0.308,
         "bullet_length_inches" => 1.2, "sight_height_inches" => 2.0, "zero_distance_yards" => 100.0 }.freeze

# 1. A refusal of the air names the reading as the hash gave it, in degrees Fahrenheit, inches of
#    mercury and feet, from every function. Through 0.53.0 the engine's own words reached the
#    caller: "atmosphere.temperature = -273.33 °C: temperature must be above absolute zero
#    (-273.15 °C)" for a "temperature_f" of -460.
cold = SHOT.merge("atmosphere" => { "temperature_f" => -460.0 })
want = "atmosphere.temperature_f = -460 °F: temperature must be above absolute zero (-459.67 °F)"
{
  "solve" => -> { BallisticsEngine.solve(cold) },
  "solve auto_zero" => -> { BallisticsEngine.solve(cold.merge("auto_zero" => true)) },
  "calculate_zero_angle" => -> { BallisticsEngine.calculate_zero_angle(cold.merge("target_distance_yards" => 300.0)) },
  "monte_carlo" => -> { BallisticsEngine.monte_carlo(cold.merge("num_simulations" => 3)) },
}.each do |name, call|
  e = error_of(&call)
  failures += check(e.is_a?(RuntimeError) && e.message == want, "#{name}: -460 F is refused in Fahrenheit (#{e&.message.to_s[0, 90]})")
end
e = error_of { BallisticsEngine.solve(SHOT.merge("atmosphere" => { "pressure_inhg" => -1.0 })) }
failures += check(e.is_a?(RuntimeError) && e.message == "atmosphere.pressure_inhg = -1 inHg: pressure must be greater than 0",
                  "a negative pressure is refused in inHg (#{e&.message})")
e = error_of { BallisticsEngine.solve(SHOT.merge("atmosphere" => { "humidity_percent" => 150.0 })) }
failures += check(e.is_a?(RuntimeError) && e.message.start_with?("atmosphere.humidity_percent = 150"),
                  "humidity 150 names atmosphere.humidity_percent (#{e&.message.to_s[0, 70]})")

# Air that cannot exist once the flight climbs: -458 F reaches 0 K at 468 ft, and an 80 degree
# shot passes it. The height is in feet and the temperature in Fahrenheit.
aloft = SHOT.merge("muzzle_angle_degrees" => 80.0, "max_range_yards" => 20_000.0,
                   "atmosphere" => { "temperature_f" => -458.0 })
e = error_of { BallisticsEngine.solve(aloft) }
failures += check(e.is_a?(RuntimeError) && e.message.start_with?("atmosphere.temperature_f = -458 °F: the air aloft would fall below absolute zero") &&
                  e.message.include?("468 ft above mean sea level"),
                  "air aloft below absolute zero is stated in °F and ft (#{e&.message.to_s[0, 110]})")

# A flight above the modelled atmosphere keeps its fps and mph words, from every function.
gale = SHOT.merge("muzzle_angle_degrees" => 30.0, "wind" => { "speed_mph" => 1e300 })
above = "trajectory failed: at a muzzle velocity of 2700.0 fps and a wind of 1.000e300 mph the flight leaves the modelled " \
        "atmosphere, which ends 275591 ft above mean sea level (check the muzzle velocity, the wind and their units)"
e = error_of { BallisticsEngine.solve(gale) }
failures += check(e&.message == above, "solve: a flight above the atmosphere is worded in fps and mph")
e = error_of { BallisticsEngine.monte_carlo(gale.merge("num_simulations" => 3)) }
failures += check(e&.message == above, "monte_carlo: a flight above the atmosphere is worded in fps and mph")
e = error_of { BallisticsEngine.calculate_zero_angle(gale.reject { |k, _| k == "muzzle_angle_degrees" }.merge("target_distance_yards" => 100.0)) }
failures += check(e&.message.to_s.end_with?(above), "calculate_zero_angle: a flight above the atmosphere is worded in fps and mph")

# 2. monte_carlo returns the miss radii of the trials that reached the target plane, about their
#    own mean point of impact, in inches. Recomputed here from the impact positions.
mc = BallisticsEngine.monte_carlo(SHOT.merge("auto_zero" => true, "num_simulations" => 400, "velocity_std_dev_fps" => 10.0,
                                              "wind_speed_std_dev_mph" => 2.0, "target_distance_yards" => 300.0))
d = mc["dispersion"]
failures += check(d.is_a?(Hash), "monte_carlo returns a dispersion hash")
arrived = mc["impact_positions"].reject { |p| p["vertical_inches"].abs > 1e8 }
failures += check(d && d["n"] == arrived.size && arrived.size > 100, "dispersion counts the arrivals only (#{d && d['n']} of #{mc['num_simulations']})")
if d
  xs = arrived.map { |p| p["lateral_inches"] }
  ys = arrived.map { |p| p["vertical_inches"] }
  cx = xs.sum / xs.size
  cy = ys.sum / ys.size
  radii = xs.zip(ys).map { |x, y| Math.hypot(x - cx, y - cy) }.sort
  pct = lambda do |p|
    rank = p * (radii.size - 1)
    lo = rank.floor
    hi = [lo + 1, radii.size - 1].min
    radii[lo] + (rank - lo) * (radii[hi] - radii[lo])
  end
  close = ->(a, b) { (a - b).abs <= 1e-9 * [1.0, b.abs].max }
  failures += check(close.(d["center_lateral_inches"], cx) && close.(d["center_vertical_inches"], cy), "the center is the mean point of impact")
  failures += check(close.(d["mean_radius_inches"], radii.sum / radii.size), "the measured mean radius is the mean of the radii about the center")
  { "r50" => 0.5, "r90" => 0.9, "r95" => 0.95, "r99" => 0.99 }.each do |name, p|
    failures += check(close.(d["#{name}_inches"], pct.(p)), "measured #{name} is the sample's percentile (#{d["#{name}_inches"]})")
  end
  sigma = d["rayleigh_sigma_inches"]
  failures += check(sigma > 0 && close.(d["rayleigh_mean_radius_inches"], sigma * Math.sqrt(Math::PI / 2)), "Rayleigh mean radius is sigma sqrt(pi/2)")
  { "r50" => 0.5, "r90" => 0.9, "r95" => 0.95, "r99" => 0.99 }.each do |name, p|
    failures += check(close.(d["rayleigh_#{name}_inches"], sigma * Math.sqrt(-2.0 * Math.log(1.0 - p))), "Rayleigh #{name} is sigma sqrt(-2 ln(1 - p))")
  end
  n = arrived.size
  supported = { "r50" => 0.5, "r90" => 0.9, "r95" => 0.95, "r99" => 0.99 }.transform_values { |p| n * (1.0 - p) >= 10.0 - 1e-9 }
  failures += check(d["measured_supported"] == supported, "measured_supported marks the percentiles with 10 shots beyond them (#{d['measured_supported']})")
end
none = BallisticsEngine.monte_carlo(SHOT.merge("num_simulations" => 3, "target_distance_yards" => 300.0, "muzzle_velocity_fps" => 300.0))
failures += check(none["dispersion"].nil? || none["dispersion"]["n"] >= 2, "fewer than two arrivals give nil, not a made-up group")

# 3. A name another surface uses, which no key here reads, is warned about with the key to give.
{
  [SHOT.merge("enable_spin_drift" => true), "solve"] => 'ignores key "enable_spin_drift" (did you mean "use_enhanced_spin_drift"?)',
  [SHOT.merge("temperature_f" => 95.0), "solve"] => 'ignores key "temperature_f" (did you mean "temperature_f" inside "atmosphere"?)',
  [SHOT.merge("wind_speed" => 5.0), "solve"] => 'ignores key "wind_speed" (did you mean "speed_mph" inside "wind"?)',
  [SHOT.merge("muzzle_velocity" => 823.0), "solve"] => 'ignores key "muzzle_velocity" (did you mean "muzzle_velocity_fps", in feet per second?)',
  [SHOT.merge("atmosphere" => { "temperature_c" => 15.0 }), "solve"] => 'ignores key "temperature_c" in "atmosphere" (did you mean "temperature_f", in degrees Fahrenheit?)',
  [SHOT.merge("wind" => { "direction" => 90.0 }), "solve"] => 'ignores key "direction" in "wind" (did you mean "direction_degrees"?)',
}.each do |(hash, fn), text|
  out, = capture_warnings { BallisticsEngine.public_send(fn, hash) }
  failures += check(out.include?(text), "#{fn} warns: #{text} (#{out.strip.lines.first.to_s.strip})")
end
out, = capture_warnings { BallisticsEngine.solve(SHOT.merge(enable_spin_drift: true)) }
failures += check(out.include?(':enable_spin_drift') && out.include?('did you mean "use_enhanced_spin_drift"?'), "a Symbol alias names the String key (#{out.strip})")
out, = capture_warnings { BallisticsEngine.solve(SHOT.merge("use_enhanced_spin_drift" => true)) }
failures += check(out.empty?, "the real switch draws no warning")
out, = capture_warnings { BallisticsEngine.monte_carlo(SHOT.merge("num_simulations" => 3, "velocity_std_dev" => 5.0)) }
failures += check(out.include?('did you mean "velocity_std_dev_fps"?'), "monte_carlo warns about a spread named without its unit (#{out.strip})")

puts(failures.zero? ? "\nALL CHECKS PASSED" : "\n#{failures} CHECK(S) FAILED")
exit(failures.zero? ? 0 : 1)
