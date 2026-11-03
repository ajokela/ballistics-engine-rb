# frozen_string_literal: true
#
# Humidity (engine 0.50.0): `atmosphere.humidity_percent` is a PERCENT, as it always was in
# this binding. The engine now validates it at every boundary, and a refusal surfaces as a
# Ruby RuntimeError carrying the engine's message.

require "ballistics_engine"

failures = 0
def check(cond, msg)
  puts(cond ? "ok:   #{msg}" : "FAIL: #{msg}")
  cond ? 0 : 1
end

BASE = {
  "bc" => 0.5, "bullet_weight_grains" => 168.0, "muzzle_velocity_fps" => 2650.0,
  "bullet_diameter_inches" => 0.308, "bullet_length_inches" => 1.2,
  "sight_height_inches" => 1.5, "zero_distance_yards" => 100.0,
  "drag_model" => "G7", "max_range_yards" => 500.0
}.freeze

def solve_rh(rh)
  BallisticsEngine.solve(BASE.merge("atmosphere" => { "humidity_percent" => rh }))
end

def refusal(call)
  call.call
  nil
rescue RuntimeError => e
  e.message
end

# In-band readings fly; a sensor reading just over 100 is read as 100.
failures += check(solve_rh(0.0)["impact_velocity_fps"].is_a?(Float), "0 % flies")
failures += check(solve_rh(100.0)["impact_velocity_fps"] == solve_rh(104.0)["impact_velocity_fps"],
                  "104 % (inside the sensor band) flies as 100 %")
# The unit is a percent: 50 equals the omitted default, 0.5 does not.
failures += check(solve_rh(50.0)["impact_velocity_fps"] == BallisticsEngine.solve(BASE.merge("atmosphere" => {}))["impact_velocity_fps"],
                  "50 % equals an atmosphere hash that omits humidity")
failures += check(solve_rh(0.5)["impact_velocity_fps"] != solve_rh(50.0)["impact_velocity_fps"],
                  "0.5 is half a percent, not a fraction")

# Out-of-band and non-finite readings are refused with the engine's message.
[150.0, -20.0, Float::NAN].each do |rh|
  msg = refusal(-> { solve_rh(rh) })
  failures += check(msg && msg.include?("relative humidity"),
                    "solve refuses humidity #{rh} (#{msg.inspect})")
end
zmsg = refusal(lambda {
  BallisticsEngine.calculate_zero_angle(
    BASE.merge("target_distance_yards" => 300.0, "atmosphere" => { "humidity_percent" => 150.0 })
  )
})
failures += check(zmsg && zmsg.include?("relative humidity"),
                  "calculate_zero_angle refuses humidity 150 (#{zmsg.inspect})")

puts(failures.zero? ? "\nALL CHECKS PASSED" : "\n#{failures} CHECK(S) FAILED")
exit(failures.zero? ? 0 : 1)
