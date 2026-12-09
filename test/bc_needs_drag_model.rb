# frozen_string_literal: true
#
# A BC is never flown without the drag model the caller named (the owner's rule, 2026-12-07).
# On every entry point that takes a BC: a BC without its model raises, a BC with its model flies
# exactly what it flew before, and a call with neither fails as it always has (Ruby has no
# default BC). 0.51.1 read a model-less BC as G7; the CLI's `-b` without `--drag-model` is G1 and
# is unchanged. CLI numbers: `ballistics <command> -v 2700 -b 0.475 -m 168 -d 0.308` (0.52,
# commit 5e80c41), re-baselined from the 0.53.0 CLI where 0.53.0 moved them (old -> new beside
# each): an omitted pressure is 1013.25 hPa, not 29.92 inHg, and the drag kernels convert m/s to
# fps with the exact 1 / 0.3048.

require "ballistics_engine"
require "json"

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

def msg(key, value)
  "#{key} #{value} was given without drag_model; a BC means nothing without the drag model it was " \
    "published for, so pass drag_model (g1, g2, g5, g6, g7, g8, gi, gs or ra4)."
end

LOAD = {
  "bc" => 0.475, "bullet_weight_grains" => 168.0, "muzzle_velocity_fps" => 2700.0,
  "bullet_diameter_inches" => 0.308, "bullet_length_inches" => 1.2,
  "sight_height_inches" => 2.0, "zero_distance_yards" => 100.0
}.freeze
CLI_FLIGHT = LOAD.merge("muzzle_height_inches" => 60.0, "ground_threshold_yards" => -1e9).freeze
STILL = { "num_simulations" => 3, "velocity_std_dev_fps" => 0.0, "angle_std_dev_radians" => 0.0,
          "bc_std_dev" => 0.0, "wind_speed_std_dev_mph" => 0.0, "azimuth_std_dev_radians" => 0.0 }.freeze

# 1. Without the model: ArgumentError, with the rule's message, from every hash function.
{
  "solve" => -> { BallisticsEngine.solve(CLI_FLIGHT) },
  "solve with auto_zero" => -> { BallisticsEngine.solve(CLI_FLIGHT.merge("auto_zero" => true)) },
  "solve with bc_segments_data" => lambda {
    BallisticsEngine.solve(CLI_FLIGHT.merge("use_bc_segments" => true,
                                            "bc_segments_data" => [[0.0, 5000.0, 0.475]]))
  },
  "calculate_zero_angle" => -> { BallisticsEngine.calculate_zero_angle(LOAD.merge("target_distance_yards" => 100.0)) },
  "monte_carlo" => -> { BallisticsEngine.monte_carlo(LOAD.merge(STILL)) },
  "monte_carlo with base_inputs" => -> { BallisticsEngine.monte_carlo(STILL.merge("base_inputs" => LOAD)) }
}.each do |name, call|
  e = error_of(&call)
  failures += check(e.is_a?(ArgumentError) && e.message == msg("bc", "0.475"),
                    "#{name}: bc without drag_model raises ArgumentError (#{e.class}: #{e&.message})")
end
e = error_of { BallisticsEngine.solve(CLI_FLIGHT.merge("bc" => 1, "drag_model" => nil)) }
failures += check(e.is_a?(ArgumentError) && e.message == msg("bc", "1"), "drag_model => nil is no model (#{e&.message})")

# 2. With the model: the CLI's numbers. G1 is the CLI's `-b` default; G7 is `--drag-model g7`.
#    0.52.0: G1 1.7000454885887082 s and -10.36244197415071 yd, G7 1.3531293217929952 s and
#    -6.985890803372957 yd.
r = BallisticsEngine.solve(CLI_FLIGHT.merge("drag_model" => "G1"))
failures += check(r["time_of_flight"] == 1.7000788317911244 && r["points"].last["y"] == -10.362803116879977,
                  "solve G1 is the CLI's `trajectory --ignore-ground-impact` (#{r['time_of_flight']} s)")
r = BallisticsEngine.solve(CLI_FLIGHT.merge("drag_model" => "g7"))
failures += check((r["time_of_flight"] - 1.3531414958660757).abs < 1e-12 && (r["points"].last["y"] - -6.985998832224806).abs < 1e-11,
                  "solve g7 is the CLI's `--drag-model g7` (#{r['time_of_flight']} s, #{r['points'].last['y']} yd)")
{ "G1" => 1.2512207031250004, "G7" => 1.23443603515625 }.each do |dm, mrad|
  z = BallisticsEngine.calculate_zero_angle(LOAD.merge("drag_model" => dm, "target_distance_yards" => 100.0))["zero_angle_radians"] * 1000
  failures += check((z - mrad).abs < 1e-12, "calculate_zero_angle #{dm} is the CLI's `zero` (#{z} mrad)")
end
# monte-carlo (0.52.0: G1 405.17226707132073 m, G7 428.9937656792303 m).
{ "G1" => 405.17227001958867, "G7" => 428.9937672839089 }.each do |dm, m|
  got = BallisticsEngine.monte_carlo(LOAD.merge(STILL, "drag_model" => dm))["ranges_yards"].first * 0.9144
  nested = BallisticsEngine.monte_carlo(STILL.merge("base_inputs" => LOAD.merge("drag_model" => dm)))["ranges_yards"].first * 0.9144
  failures += check((got - m).abs < 1e-9 && got == nested, "monte_carlo #{dm} is the CLI's `monte-carlo` (#{got} m)")
end

# 3. Neither BC nor model: `bc` is required, as it always was (no default pair to fall back on).
e = error_of { BallisticsEngine.solve(LOAD.reject { |k, _| k == "bc" }) }
failures += check(e.is_a?(KeyError) && e.message.include?("bc"), "no bc and no drag_model raises KeyError for bc (#{e&.message})")

# 4. bridge_call: the engine's card service flies a request without `drag_model` as G7 (so stored
#    card requests reprint), so the binding refuses it first, in band, in the bridge's shape.
def call(cmd, req) = JSON.parse(BallisticsEngine.bridge_call(JSON.generate("api_version" => 1, "command" => cmd, "request" => req)))
card = { "muzzle_velocity" => 2700.0, "ballistic_coefficient" => 0.475, "mass" => 168.0, "diameter" => 0.308,
         "zero_distance" => 100.0, "start" => 100.0, "end" => 1000.0, "step" => 100.0, "wind_speeds" => [10.0] }
engine = call("meta.version", {})["engine_version"]
%w[card.range_table card.come_ups card.wind].each do |c|
  o = call(c, card)
  failures += check(o["ok"] == false && o["error"]["code"] == "invalid_request" && o["error"]["message"] == msg("ballistic_coefficient", "0.475") &&
                    o["engine_version"] == engine,
                    "#{c}: ballistic_coefficient without drag_model is refused in band (#{o.dig('error', 'message').to_s[0, 60]}...)")
  o = call(c, card.merge("drag_model" => nil))
  failures += check(o["ok"] == false && o["error"]["message"] == msg("ballistic_coefficient", "0.475"), "#{c}: drag_model null is no model")
end
# With the model, the engine answers: the 600 yd rows are the CLI's `range-table --drag-model g7
# --wind-speed 0`, `come-ups --drag-model g1` and `wind-card --drag-model g7 --wind-speeds 10`, each
# with `--zero-distance 100 --sight-height 1.5 --start 100 --end 1000 --step 100`, to the bit.
# 0.53.0 moved them (the card's omitted pressure is 1013.25 hPa, and the exact m/s to fps): drop
# 77.88530211398012 -> 77.88598334366591 in at 2150.898998769517 -> 2150.8776460615045 fps, come-up
# 1.174338697850977 -> 1.1743706564661909 at 1678.5182796508604 -> 1678.4820932757614 fps, wind
# -0.6559576039589818 -> -0.65598803226544.
row = call("card.range_table", card.merge("drag_model" => "g7"))["result"]["rows"].find { |x| x["range"] == 600.0 }
failures += check(row["drop_linear"] == 77.88598334366591 && row["velocity"] == 2150.8776460615045, "card.range_table g7 rows are the CLI's (#{row['drop_linear']} in)")
row = call("card.come_ups", card.merge("drag_model" => "g1"))["result"]["rows"].find { |x| x["range"] == 600.0 }
failures += check(row["come_up"] == 1.1743706564661909 && row["velocity"] == 1678.4820932757614, "card.come_ups g1 rows are the CLI's (#{row['come_up']})")
row = call("card.wind", card.merge("drag_model" => "g7"))["result"]["rows"].find { |x| x["range"] == 600.0 }
failures += check(row["wind_columns"] == [-0.65598803226544], "card.wind g7 rows are the CLI's (#{row['wind_columns'].inspect})")
# Neither: the engine's own refusal of the missing BC.
o = call("card.range_table", card.reject { |k, _| k == "ballistic_coefficient" })
failures += check(o["error"]["message"] == "card.range_table request rejected: missing field `ballistic_coefficient`",
                  "card.range_table with neither is the engine's missing-field refusal")
# card.pdf is not compiled into this build: the engine's unknown-command answer, not the refusal.
o = call("card.pdf", card)
failures += check(o["error"]["code"] == "unknown_command", "card.pdf (not in this build) answers unknown_command")
# The other BC-taking commands already require the model (solve-json v1 shown).
o = call("solve", { "schema_version" => 1,
                    "projectile" => { "mass_kg" => 0.01089, "diameter_m" => 0.00782, "ballistic_coefficient" => 0.475 },
                    "rifle" => { "muzzle_velocity_mps" => 822.96, "sight_height_m" => 0.0508 },
                    "shot" => { "max_range_m" => 500.0, "muzzle_angle_rad" => 0.0 }, "atmosphere" => {}, "wind" => {}, "solver" => { "method" => "rk4", "time_step_s" => 0.001 }, "effects" => {}, "sampling" => { "interval_m" => 100.0 } })
why = o.dig("error", "details", "error", "message").to_s
failures += check(o["ok"] == false && why.include?("drag_model"),
                  "bridge solve without projectile.drag_model is refused by the engine (#{why})")

puts(failures.zero? ? "\nALL CHECKS PASSED" : "\n#{failures} CHECK(S) FAILED")
exit(failures.zero? ? 0 : 1)
