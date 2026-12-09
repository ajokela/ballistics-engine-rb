# frozen_string_literal: true
#
# A key left out flies what the CLI flies when the same flag is left out (0.52.0). Every pinned
# number comes from the CLI on the same load, run as noted: `ballistics <command> -v 2700
# -b 0.475 -m 168 -d 0.308`, which is a 168 gr .308 at 2700 fps with the CLI's 2 in sight
# height. Re-baselined from the 0.53.0 CLI where 0.53.0 moved a number (old -> new beside it):
# an omitted pressure is now 1013.25 hPa, not 29.92 inHg (1013.21 hPa), and every unit
# conversion uses its exact constant (the drag kernels' m/s to fps is 1 / 0.3048, not 3.28084). A bore 60 in above the ground with no ground stop (`muzzle_height_inches` 60,
# `ground_threshold_yards` -1e9) is the CLI's `--ignore-ground-impact` flight. The load names
# G1, the CLI's `-b` default: a BC is never flown without its drag model, so `drag_model` has no
# default (bc_needs_drag_model.rb).

require "ballistics_engine"

failures = 0
def check(cond, msg)
  puts(cond ? "ok:   #{msg}" : "FAIL: #{msg}")
  cond ? 0 : 1
end

def close?(a, b, tol)
  !a.nil? && (a - b).abs <= tol
end

LOAD = {
  "bc" => 0.475, "bullet_weight_grains" => 168.0, "muzzle_velocity_fps" => 2700.0,
  "bullet_diameter_inches" => 0.308, "bullet_length_inches" => 1.2,
  "sight_height_inches" => 2.0, "zero_distance_yards" => 100.0, "drag_model" => "G1"
}.freeze
CLI_FLIGHT = LOAD.merge("muzzle_height_inches" => 60.0, "ground_threshold_yards" => -1e9).freeze

def zero_mrad(h)
  BallisticsEngine.calculate_zero_angle(h.merge("target_distance_yards" => 100.0))["zero_angle_radians"] * 1000.0
end

def muzzle_fps(h)
  BallisticsEngine.solve(h.merge("max_range_yards" => 100.0))["points"][0]["velocity_fps"]
end

# 1. G1 is the CLI's `-b` default. `zero --target-distance 100`: 1.2512207031250004 mrad (G7
#    is 1.23443603515625).
z = zero_mrad(LOAD)
failures += check(close?(z, 1.2512207031250004, 1e-12), "G1 zero is the CLI's G1 zero (#{z} mrad)")
failures += check(close?(zero_mrad(LOAD.merge("drag_model" => "G7")), 1.23443603515625, 1e-12), "G7 zero is the CLI's --drag-model g7 zero")

# 2. max_range_yards and the atmosphere left out fly the CLI's trajectory:
#    `trajectory --auto-zero 100 --ignore-ground-impact` ends at 1000 yd, time of flight
#    1.7000423100615587 s, 1199.6523378096624 fps, y -9.11127183754999 yd (0.52.0:
#    1.7000089689225424 s, 1199.6894647910087 fps, -9.11091071120966 yd, in 29.92 inHg air). The
#    same numbers come back to the last digit, so the tolerances only absorb a last-bit
#    difference.
r = BallisticsEngine.solve(CLI_FLIGHT.merge("auto_zero" => true))
last = r["points"].last
failures += check(close?(r["max_range_yards"], 1000.0, 1e-9), "no max_range_yards stops at the CLI's 1000 yd (#{r['max_range_yards']})")
failures += check(close?(r["time_of_flight"], 1.7000423100615587, 1e-12), "time of flight is the CLI's (#{r['time_of_flight']})")
failures += check(close?(r["impact_velocity_fps"], 1199.6523378096624, 1e-9), "impact velocity is the CLI's (#{r['impact_velocity_fps']})")
failures += check(close?(last["y"], -9.11127183754999, 1e-11), "height at 1000 yd is the CLI's (#{last['y']})")
empty_atm = BallisticsEngine.solve(CLI_FLIGHT.merge("auto_zero" => true, "atmosphere" => {}))
failures += check(empty_atm["time_of_flight"] == r["time_of_flight"] && empty_atm["points"].last["y"] == last["y"],
                  "no atmosphere hash flies the same air as an empty one (59 F, 1013.25 hPa)")

# 3. twist_rate_inches left out is the CLI's Miller twist, not 1:10. `trajectory
#    --bullet-length 1.2 --auto-zero 100 --ignore-ground-impact --enable-spin-drift`: 0.2818994567207554
#    yd of spin drift at 1000 yd (with --twist-rate 10: 0.3451955782754569). 0.52.0: 0.28189648243159415
#    and 0.3451929655089102.
spin = BallisticsEngine.solve(CLI_FLIGHT.merge("auto_zero" => true, "use_enhanced_spin_drift" => true))
drift = spin["points"].last["z"]
failures += check(close?(drift, 0.2818994567207554, 1e-12), "spin drift with no twist is the CLI's (#{drift} yd)")
ten = BallisticsEngine.solve(CLI_FLIGHT.merge("auto_zero" => true, "use_enhanced_spin_drift" => true, "twist_rate_inches" => 10.0))
failures += check(close?(ten["points"].last["z"], 0.3451955782754569, 1e-12), "a stated 1:10 twist still flies 1:10 (#{ten['points'].last['z']} yd)")

# 4. The powder model switched on alone is the CLI's 1 fps/F from 70 F, and it reads the shot's
#    air temperature. `trajectory --use-powder-sensitivity --temperature 95`: 2725.0 fps at the
#    muzzle; with --powder-temp-sensitivity 2: 2750.0; with --powder-temp 59: 2736.0; with
#    --powder-temp-curve 40:2650,100:2750: 2741.666666666667.
hot = { "atmosphere" => { "temperature_f" => 95.0 } }
v = muzzle_fps(LOAD.merge(hot, "use_powder_sensitivity" => true))
failures += check(close?(v, 2725.0, 1e-9), "powder switched on alone at 95 F is the CLI's 2725 fps (#{v})")
v = muzzle_fps(LOAD.merge(hot, "use_powder_sensitivity" => true, "powder_temp_sensitivity" => 2 * 0.54864))
failures += check(close?(v, 2750.0, 1e-9), "a 2 fps/F slope (1.09728 m/s per C) from 70 F is the CLI's 2750 fps (#{v})")
v = muzzle_fps(LOAD.merge(hot, "use_powder_sensitivity" => true, "powder_temp_f" => 59.0))
failures += check(close?(v, 2736.0, 1e-9), "a 59 F reference is the CLI's 2736 fps (#{v})")
v = muzzle_fps(LOAD.merge(hot, "powder_temp_curve" => [[40.0, 2650.0], [100.0, 2750.0]]))
failures += check(close?(v, 2741.666666666667, 1e-9), "a powder curve is read at the 95 F air, as the CLI (#{v})")
v = muzzle_fps(LOAD.merge(hot))
failures += check(close?(v, 2700.0, 1e-9), "powder switched off leaves 2700 fps (#{v})")

# 5. monte_carlo flies the CLI's monte-carlo geometry when the hash leaves it out: the bore
#    1.5 m above the ground and the ground at 0, so a trial ends where it reaches the ground.
#    With every spread at 0 each trial is the same shot. `monte-carlo --velocity-std 0
#    --angle-std 0 --bc-std 0 --wind-std 0`: mean_range 405.17227001958867 m at
#    584.4921794056793 m/s; with --drag-model g7: 428.9937672839089 m; with --angle 0.2:
#    586.8361557415794 m. (0.52.0, before the exact m/s to fps factor: 405.17226707132073,
#    428.99376567923025 and 586.8361473970622 m; 0.51.1 ran every one of these to its 2000 m
#    range cap.) The ranges come back in yards, so the tolerance allows the yard conversion's
#    last bits.
still = { "num_simulations" => 5, "velocity_std_dev_fps" => 0.0, "angle_std_dev_radians" => 0.0,
          "bc_std_dev" => 0.0, "wind_speed_std_dev_mph" => 0.0, "azimuth_std_dev_radians" => 0.0 }
[[{}, 405.17227001958867, 584.4921794056793], [{ "drag_model" => "G7" }, 428.9937672839089, 690.2363195846541],
 [{ "muzzle_angle_degrees" => 0.2 }, 586.8361557415794, 493.4762987350953]].each do |extra, range_m, vel_mps|
  mc = BallisticsEngine.monte_carlo(LOAD.merge(still, extra))
  got_m = mc["ranges_yards"].first * 0.9144
  got_v = mc["impact_velocities_fps"].first * 0.3048
  failures += check(close?(got_m, range_m, 1e-9) && mc["ranges_yards"].uniq.size == 1,
                    "monte_carlo #{extra.inspect} ends on the ground where the CLI's does (#{got_m} m)")
  failures += check(close?(got_v, vel_mps, 1e-9), "monte_carlo #{extra.inspect} lands at the CLI's velocity (#{got_v} m/s)")
end
raised = BallisticsEngine.monte_carlo(LOAD.merge(still, "muzzle_height_inches" => 0.0, "ground_threshold_yards" => -1e9))
failures += check(raised["ranges_yards"].first * 0.9144 > 1999.0, "a stated muzzle height and ground still fly as given")

# 6. A bc_segments_data hash without its BC is refused; it used to fly a BC of 0 (the bullet
#    stopped 0.055 yd out after 100 s). The CLI's --bc-segment cannot leave the BC out.
begin
  BallisticsEngine.solve(LOAD.merge("use_bc_segments" => true,
                                    "bc_segments_data" => [{ "velocity_min_fps" => 0.0, "velocity_max_fps" => 5000.0 }]))
  failures += check(false, "a BC segment without a bc raises ArgumentError (it returned a trajectory)")
rescue ArgumentError => e
  failures += check(e.message.include?("bc"), "a BC segment without a bc raises ArgumentError (#{e.message})")
end
seg = BallisticsEngine.solve(LOAD.merge("use_bc_segments" => true,
                                        "bc_segments_data" => [{ "velocity_min_fps" => 0.0, "velocity_max_fps" => 5000.0, "bc_value" => 0.475 }]))
failures += check(seg["max_range_yards"] > 999.0, "a BC segment given as bc_value still flies")

# 7. drag_model reads every model the CLI's --drag-model does, in any letter case, and refuses
#    the rest as the CLI does. `zero --target-distance 100 --drag-model <m>` (mrad).
{ "g2" => 1.2329101562500002, "G5" => 1.2390136718750002, "g6" => 1.2359619140625002,
  "GI" => 1.2527465820312504, "gs" => 1.28021240234375, "Ra4" => 1.2496948242187504 }.each do |m, cli|
  begin
    got = zero_mrad(LOAD.merge("drag_model" => m))
    failures += check(close?(got, cli, 1e-12), "drag_model #{m.inspect} flies the CLI's #{m.downcase} zero (#{got} mrad)")
  rescue ArgumentError => e
    failures += check(false, "drag_model #{m.inspect} flies the CLI's #{m.downcase} zero (#{e.message})")
  end
end
begin
  zero_mrad(LOAD.merge("drag_model" => "G9"))
  failures += check(false, "drag_model \"G9\" is refused")
rescue ArgumentError => e
  failures += check(e.message == "invalid value 'G9' for 'drag_model' [possible values: g1, g2, g5, g6, g7, g8, gi, gs, ra4]",
                    "drag_model \"G9\" is refused as the CLI refuses it (#{e.message})")
end

# 8. auto_zero solves the zero with the powder velocity at the shot's air temperature, as the
#    CLI. `trajectory --auto-zero 300 --ignore-ground-impact --use-powder-sensitivity
#    --temperature 95`: zero 0.1394888553056684 deg, 2725.0 fps at the muzzle, time of flight
#    1.6343287185332978 s, y -7.190723943568773 yd at 1000 yd (0.52.0: 1.6342987044220345 s,
#    -7.190409890441588 yd; the zero and the muzzle velocity did not move).
pz = CLI_FLIGHT.merge(hot, "use_powder_sensitivity" => true, "zero_distance_yards" => 300.0)
az = BallisticsEngine.solve(pz.merge("auto_zero" => true))
zd = BallisticsEngine.calculate_zero_angle(pz.merge("target_distance_yards" => 300.0,
                                                    "target_height_inches" => 0.0))["zero_angle_degrees"]
failures += check(close?(az["points"][0]["velocity_fps"], 2725.0, 1e-9), "auto_zero flight leaves the muzzle at 2725 fps")
failures += check(close?(az["time_of_flight"], 1.6343287185332978, 1e-12), "auto_zero with powder: time of flight is the CLI's (#{az['time_of_flight']})")
failures += check(close?(az["points"].last["y"], -7.190723943568773, 1e-11), "auto_zero with powder: y at 1000 yd is the CLI's (#{az['points'].last['y']})")
failures += check(close?(zd, 0.1394888553056684, 1e-13), "calculate_zero_angle with powder at 95 F is the CLI's zero (#{zd} deg)")

# 9. The same with a powder curve: `trajectory --auto-zero 300 --ignore-ground-impact
#    --powder-temp-curve 32:2600,100:2700 --temperature 95`: 2692.6470588235293 fps, zero
#    0.1426799196858984 deg, time of flight 1.656569929141468 s, y -7.441364730991254 yd (0.52.0:
#    1.656539618587854 s, -7.441042355732966 yd). (0.51.1 read the curve at 59 F: 2639.7 fps.)
cz = CLI_FLIGHT.merge(hot, "zero_distance_yards" => 300.0, "powder_temp_curve" => [[32.0, 2600.0], [100.0, 2700.0]])
caz = BallisticsEngine.solve(cz.merge("auto_zero" => true))
czd = BallisticsEngine.calculate_zero_angle(cz.merge("target_distance_yards" => 300.0))["zero_angle_degrees"]
failures += check(close?(caz["points"][0]["velocity_fps"], 2692.6470588235293, 1e-9), "auto_zero with a curve leaves the muzzle at the CLI's 2692.647 fps (#{caz['points'][0]['velocity_fps']})")
failures += check(close?(caz["time_of_flight"], 1.656569929141468, 1e-12), "auto_zero with a curve: time of flight is the CLI's (#{caz['time_of_flight']})")
failures += check(close?(caz["points"].last["y"], -7.441364730991254, 1e-11), "auto_zero with a curve: y at 1000 yd is the CLI's (#{caz['points'].last['y']})")
failures += check(close?(czd, 0.1426799196858984, 1e-13), "calculate_zero_angle with a curve at 95 F is the CLI's zero (#{czd} deg)")

puts(failures.zero? ? "\nALL CHECKS PASSED" : "\n#{failures} CHECK(S) FAILED")
exit(failures.zero? ? 0 : 1)
