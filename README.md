# Ballistics Engine - Ruby Bindings

High-performance ballistics calculations library for Ruby, powered by Rust.

## Updating to 0.54.0

0.54.0 runs on engine 0.54.0. Here is what changes for this gem:
- a refusal of the shot's air is worded in the units you gave it;
- `monte_carlo` returns the miss radii and their sigma interval;
- a plastic tip, and a `stability` function;
- sampled flights return the exact zero crossings;
- an ignored key names the key to give.

Results move only where the engine's did: the Sg of a load slower than 1120 fps, and which
samples carry the `ZeroCrossing` flag. Both are below. A zero at the very end of a sampled
flight, which the engine found only by chance, is now always found.

- **A refused atmosphere names the reading as your hash gave it.** `solve`, `auto_zero`,
  `calculate_zero_angle` and `monte_carlo` now raise `RuntimeError` with the CLI's imperial
  words (°F, inHg, feet; humidity as the percent you gave) before flying. Through 0.53.0 the
  engine's metric wording reached you, naming `atmosphere.temperature` in °C for a
  `temperature_f` you never gave in °C. An `atmosphere` of `{ "temperature_f" => -460.0 }`:

  ```
  0.53.0: atmosphere.temperature = -273.33 °C: temperature must be above absolute zero (-273.15 °C)
  0.54.0: atmosphere.temperature_f = -460 °F: temperature must be above absolute zero (-459.67 °F)
  ```

  A humidity refusal names `atmosphere.humidity_percent` (it named `atmosphere.humidity`). A negative `pressure_inhg` reads `atmosphere.pressure_inhg = -1 inHg: pressure must be greater
  than 0` (it was `atmosphere.pressure = -33.86 hPa: ...`), and air that cannot exist aloft on
  a high shot states the temperature in °F and the height in feet
  (`atmosphere.temperature_f = -458 °F: the air aloft would fall below absolute zero: ... reaches
  0 K at 468 ft above mean sea level ...`). A flight carried above the modelled atmosphere keeps
  its words in fps and mph (see 0.53.0 below). Code that matched the old text should match the
  new. `bridge_call` is unchanged: its wire is SI, so its refusals state m/s, °C and metres.
- **`monte_carlo` returns `"dispersion"`: the miss radii of the trials that reached the target
  plane**, about their own mean point of impact, in inches, as the CLI's `monte-carlo` prints
  them ("Radii about mean point of impact") and the R package returns them. It is `nil` when
  fewer than two trials reached the plane. Keys: `n` (arrivals only), `center_lateral_inches`,
  `center_vertical_inches`; measured `mean_radius_inches`, `r50_inches`, `r90_inches`,
  `r95_inches`, `r99_inches`; Rayleigh (a circular normal fitted to every shot)
  `rayleigh_sigma_inches`, `rayleigh_mean_radius_inches`, `rayleigh_r50_inches`,
  `rayleigh_r90_inches`, `rayleigh_r95_inches`, `rayleigh_r99_inches`; and
  `measured_supported`, a hash of `r50`, `r90`, `r95`, `r99` that is false where fewer than 10
  shots lie beyond the measured radius (R50 needs 20 trials at the plane, R90 100, R95 200, R99
  1000), in which case read the Rayleigh figure. Existing keys are unchanged.
- **A plastic tip: `plastic_tip_length_inches`** in `solve`, `auto_zero`, `calculate_zero_angle`
  and `monte_carlo` (see "API Reference"). A tip needs the bullet's whole length and must be
  shorter than it; a negative, non-finite or too-long tip raises `ArgumentError`. Without the key
  nothing moves.
- **New `BallisticsEngine.stability(hash)`**, the CLI's `stability` command: Sg, status and the
  slowest twists for Sg 1.5 and 1.0, with the tip applied. A 178 gr .308, 1.40 in long, 1:10,
  2650 fps is Sg 1.73 without a tip and 2.05 with a 0.12 in tip (minimum twist for Sg 1.5 from
  1:10.7 to 1:11.7), the integration CLI's `stability -m 178 -d 0.308 -l 1.40 -t 10 -v 2650
  [--plastic-tip-length 0.12]` to the printed digit.
- **A subsonic load keeps Miller's 1120 ft/s velocity factor.** Below 1120 fps the velocity
  factor holds its 1120 fps value (Miller 2005; Courtney & Miller 2012) instead of falling with
  the velocity. A 300 BLK 220 gr .308, 1.5 in long, 1:8 at 1000 fps is Sg 1.97 on 0.53.0 and 2.05
  now (`stability -m 220 -d 0.308 -l 1.5 -t 8 -v 1000`), and every Sg computed from it (the
  `stability` function, the stability the spin-drift model reads) moves for a shot slower than
  1120 fps. Shots at or above 1120 fps do not move.
- **`sampled_points` returns the exact crossings and flags two in one interval.** `solve` with
  sampling returns `line_of_sight_crossings_yards`, and the `ZeroCrossing` flags mark the sample
  nearest each exact crossing. The Quick Start-style load `bc` 0.475 G1, 168 gr, 2700 fps,
  2 in sight, `auto_zero` at 100 yd, sampled every 100 yd to 300 yd has two crossings, 77.46 yd
  and 99.66 yd, between the 0 and 100 yd samples: the 100 yd row reads drop 0.00 and is flagged
  `ZeroCrossing` and `Apex`, where 0.53.0 flagged `Apex` alone (the CLI's `trajectory
  --auto-zero 100 --max-range 300 --sample-trajectory --sample-interval 91.44` prints the same
  rows and `Line-of-sight crossings (exact): 77.46 yd, 99.66 yd`). A flag by a change of sign
  between two samples, the rule this gem's older text described, no longer applies.
- **The sigma interval of the miss radii.** `dispersion` adds `rayleigh_sigma_lower_inches`,
  `rayleigh_sigma_upper_inches` and `sigma_confidence` (0.9): the chi-square interval for the
  Rayleigh sigma with 2(n - 1) degrees of freedom.
- **The aerodynamic jump** the gem reports is the solver's Litz model, as before; the engine's
  public jump helpers, which moved (the engine's 175 gr .308, 1:10, 10 mph example went from
  0.070 to 0.477 MOA), are not exposed by this gem, so nothing here moves.
- **A name another surface uses is ignored with the key to give.** The warning (see
  "Warnings") already named a misspelled key within two edits. It now also names the key for
  `enable_spin_drift` (`use_enhanced_spin_drift`), `muzzle_velocity` (`muzzle_velocity_fps`, in
  feet per second), `bullet_mass`, `twist_rate`, `target_distance` and the other names the
  engine, `fast_integrate`, the CLI and the other bindings use, and for a reading given at the
  top level that belongs inside `atmosphere` or `wind` (`temperature_f`, `wind_speed`).
  Nothing else changes: the key is still ignored.

## Updating to 0.53.0

0.53.0 links engine 0.53.0. A pressure you leave out is the ICAO 1013.25 hPa in every
function, as the CLI's imperial `--pressure` left out now is. Every unit conversion uses its
exact constant. `use_bc_segments` without a ladder flies the ladder the engine estimates from
the bullet. The sampled zero-crossing flag marks the sample nearest the crossing. And two
flags that did nothing in some calls now raise there, as the CLI now refuses them. The
numbers below are from runs of the released 0.52.0 gem and 0.53.0 on the Quick Start load
(168 gr .308, G7 BC 0.223, 2650 fps, 1.5 in sight height, `auto_zero` at 100 yd, 10 mph from
90°, 72 °F / 29.31 inHg / 50 % / 600 ft), with one key changed as stated. The changes
`solve`, `calculate_zero_angle` and `monte_carlo` show come first; those only `bridge_call`
reaches follow under "Engine 0.53.0". The engine's
[CHANGELOG](https://github.com/ajokela/ballistics-engine/blob/main/CHANGELOG.md) has the rest.

**What moves.**
- **A pressure left out is 1013.25 hPa** (29.92126 inHg) in `solve` and `calculate_zero_angle`,
  as it already was in `monte_carlo`. It was 29.92 inHg (1013.21 hPa), the CLI's old imperial
  default, so the same shot flew different air in imperial and in metric. This is the air of no
  `atmosphere` hash, an empty one, or one without `pressure_inhg` at sea level; above 1 m of
  altitude a missing pressure still flies the ICAO standard air at `altitude_feet`. The Quick
  Start load without its `atmosphere`:

  | No `atmosphere` hash | 0.52.0 | 0.53.0 |
  |---|---|---|
  | time of flight to 1000 yd | 1.832143 s | 1.832186 s |
  | velocity at 1000 yd | 1050.8048 fps | 1050.7823 fps |
  | energy at 1000 yd | 411.8315 ft·lbf | 411.8139 ft·lbf |
  | drop at 300, 600 and 1000 yd | 15.4386, 104.1110 and 444.6734 in | 15.4388, 104.1132 and 444.6913 in |
  | wind drift at 1000 yd | -123.2117 in | -123.2193 in |
  | `calculate_zero_angle` at 1000 yd | 46.38474 MOA | 46.38671 MOA |

  `"pressure_inhg" => 29.92` flies the old air: 444.6732 in at 1000 yd, which differs from
  0.52.0's 444.6734 by the exact inch of mercury below. The 600 yd zero lands on the same
  angle in both, 20.498436 MOA. The Quick Start's own `atmosphere` states its pressure, so it
  moves only by the conversions below.
- **Every unit conversion is exact.** The gem converted inHg to hPa with 33.8639 (now
  33.86388640341), metres to inches with 39.37007874 (now 1/0.0254) and joules to ft·lbf with
  0.737562 (now 0.7375621493). The engine's drag converts m/s to fps with 1/0.3048, where it
  used 3.28084. Results move in their last digits, up to about 8e-7 relative. The Quick Start
  load reaches 1000 yd in 1.7899392 s (was 1.7899396) at 1082.27960 fps (was 1082.27930) with
  436.87227 ft·lbf (was 436.87194), dropping 427.87851 in (was 427.87869) and drifting
  -115.78388 in (was -115.78396); the lines the Quick Start prints do not change. A
  `monte_carlo` trial with every spread at 0 and all three Quick Start keys ends at
  494.065432 yd at 1775.53096 fps (was 494.065397 yd at 1775.53065 fps).
- **`use_bc_segments` with no ladder flies the ladder the engine estimates from the bullet**,
  in `solve`, `auto_zero`, `calculate_zero_angle` and `monte_carlo`, as the CLI's
  `trajectory --use-bc-segments` does. With no `bc_segments_data` and no `bc_segments`, 0.52.0
  flew the scalar BC, as if the flag were off. The Quick Start load with
  `"use_bc_segments" => true`:

  | `use_bc_segments`, no ladder | 0.52.0 | 0.53.0 |
  |---|---|---|
  | time of flight to 1000 yd | 1.790 s | 1.825 s |
  | velocity at 1000 yd | 1082.28 fps | 1057.66 fps |
  | drop at 300, 600 and 1000 yd | 15.27, 102.03 and 427.88 in | 15.34, 103.16 and 440.95 in |
  | wind drift at 1000 yd | -115.78 in | -122.04 in |
  | `calculate_zero_angle` at 600 yd, its `atmosphere` | 20.1627 MOA | 20.3424 MOA |
  | `monte_carlo` level trial, every spread 0 | 431.94 yd at 1845.8 fps | 430.96 yd at 1827.5 fps |

  The engine CHANGELOG's bullet (140 gr .264, G7 0.326, 2710 fps) reaches 500 yd at
  2044.81 fps with the flag and 2051.20 fps without, the CLI's numbers to the bit. Leave the
  flag off to fly the scalar BC. A ladder you give flies as before.
- **The `ZeroCrossing` flag of `sampled_points` marks the sample nearest each crossing** of the
  line of sight, as the CLI's sampled table now does. It marked the first sample past each
  crossing. The Quick Start load sampled every 100 yd (`enable_trajectory_sampling`,
  `sample_interval_yards` 100) flagged 100 yd (`ZeroCrossing`, `Apex`) and 200 yd, 4.26 in
  low; it now flags 100 yd alone. Zeroed at 200 yd and flown to 500 yd, it flagged 100 yd
  (`ZeroCrossing`, `Apex`) and 300 yd, 8.87 in low; 0.53.0 flagged 100 yd (`ZeroCrossing`,
  `Apex`) and 200 yd (`ZeroCrossing`); 0.54.0 flags the exact crossings, below. The samples'
  distances, drops, drifts and times move only as above.

**What is new.**
- `solve` with `enable_pitch_damping` returns `max_pitch_damping` beside `min_pitch_damping`:
  the least damped coefficient met in flight. Above 0 the flight crossed a band where pitch
  damping destabilizes the bullet, so this, not `min_pitch_damping`, is the one a stability
  verdict reads. The Quick Start load: -5.0 and 1.9681. The CLI's `trajectory -v 2700 -b 0.475
  -m 168 -d 0.308 --ignore-ground-impact --enable-pitch-damping -o json` gives 1.9770642305568413,
  as `solve` does for the same load.

**Newly erroring calls.**
- **`enable_coriolis` without `latitude_degrees` raises `ArgumentError`** in `solve`,
  `calculate_zero_angle` and `monte_carlo`, as the CLI's `trajectory --enable-coriolis` without
  `--latitude` now exits 1:

  ```
  enable_coriolis needs latitude_degrees: the Coriolis deflection follows from the latitude, which has no default; add latitude_degrees (and shot_direction_degrees, else the shot is taken as due north)
  ```

  0.52.0 flew no Coriolis there: the Quick Start load with `enable_coriolis` alone dropped
  427.879 in at 1000 yd, as without it. Add the latitude or drop the flag.
- **`use_cluster_bc` raises `ArgumentError` where it cannot apply**, in the same three
  functions, as the CLI's `--use-cluster-bc` now does: with a `drag_model` other than G7,
  beside `use_bc_segments`, or beside `bc_segments`:

  ```
  use_cluster_bc corrects a G7 BC (its ladder is fitted against the G7 curve), and this load flies on G1; give the bullet's G7 BC with drag_model G7, or drop use_cluster_bc
  use_cluster_bc corrects a single BC for velocity, and use_bc_segments already varies the BC with velocity (bc_segments_data, or the ladder estimated from the bullet when none is given); drop use_cluster_bc or use_bc_segments
  use_cluster_bc corrects a single BC for velocity, and bc_segments already vary the BC with Mach; drop use_cluster_bc or bc_segments
  ```

  0.52.0 flew the first two without a word: on G1 the correction did nothing (the Quick Start
  load on G1 reached 1000 yd at 788.337 fps with or without it), and beside `use_bc_segments`
  it corrected the scalar BC while the flag did nothing (1084.699 fps, as `use_cluster_bc`
  alone). A single G7 BC is corrected as before: 1084.6989 fps (was 1084.6986, the
  conversions).
- **A flight carried above the modelled atmosphere names the flight, not the temperature.** An
  absurd muzzle velocity or wind can carry the bullet above the 84 km the engine models; that
  still raises `RuntimeError`, with a new message in fps and mph, the CLI's words. The Quick
  Start load launched at 30° into a 1e300 mph wind:

  ```
  0.52.0: temperature_c = 22.22222222222222: the air aloft would fall below absolute zero: from this temperature the standard lapse reaches 0 K at 187927 m above mean sea level, which this flight reaches (check the temperature and its unit)
  0.53.0: trajectory failed: at a muzzle velocity of 2650.0 fps and a wind of 1.000e300 mph the flight leaves the modelled atmosphere, which ends 275591 ft above mean sea level (check the muzzle velocity, the wind and their units)
  ```

  `calculate_zero_angle` puts its own prefix before it (`Unable to find zero angle for target
  distance 300: ` for a 300 yd target). Code that matched the old text should match the new.

### Engine 0.53.0

The gem links engine 0.53.0 (0.52.0 linked 0.52.0). These are the engine's changes only
`bridge_call` reaches; the ones above reach every function. Numbers are from runs of the 0.52.0
gem and this release, or are the engine CHANGELOG's own.

**What moves.**
- **A card request with no `pressure` flies 1013.25 hPa** in either `pressure_unit`; in inHg it
  was 29.92. A Quick Start `card.range_table` (`"drag_model" => "g7"`, no wind) reads at
  1000 yd a drop of 444.6877 in at 1050.7586 fps (was 444.6698 in at 1050.7811 fps). `true.*`
  requests with no pressure fly 1013.25 hPa too (engine CHANGELOG).
- **`card.range_table` reads every column from the flight through the wind.** Its drop,
  velocity, energy and time came from a second, windless flight, so a head- or tailwind moved
  only the wind column. The Quick Start card at 1000 yd:

  | `wind_speed`, `wind_direction_deg` | 0.52.0 | 0.53.0 |
  |---|---|---|
  | 10 mph, 0° (head) | 444.67 in, 1050.78 fps, 1.8321 s | 450.72 in, 1035.09 fps, 1.8456 s |
  | 20 mph, 0° (head) | 444.67 in, 1050.78 fps, 1.8321 s | 456.97 in, 1019.35 fps, 1.8595 s |
  | 10 mph, 90° (cross) | 444.6698 in, 1050.7811 fps | 444.6913 in, 1050.7823 fps |
- **A metric profile with no temperature or pressure is 15 °C and 1013.25 hPa** in
  `profile.normalize` and `profile.validate`. It was read as 59 °C and 29.92 hPa, air no flight
  can fly, so `profile.validate` answered `"valid": false` (`no such air exists`). An imperial
  profile keeps 59 °F and 29.92 inHg.

**What is new.**
- **`solve` and the card requests read a drag model in any case.** The card requests refused
  `"G7"` (``unknown variant `G7`, expected one of `g1`, `g7`, ...``) and `solve` refused `"g7"`.

**Newly erroring calls.**
- **`solve` answers a flight carried above the modelled atmosphere with `solve_failed`**, naming
  the muzzle velocity and the wind in SI: `trajectory failed: at a muzzle velocity of 807.7 m/s
  and a wind of 1.000e300 m/s the flight leaves the modelled atmosphere, which ends 84000 m
  above mean sea level (check the muzzle velocity, the wind and their units)`. It was
  `invalid_value` at `$.atmosphere.temperature_k`, blaming the station temperature.
- `true.dsf`'s supersonic refusal reads `observation at Mach … is supersonic (the DSF ceiling is
  Mach …); calibrate the muzzle velocity first, then derive DSF points at Mach … or below`; it
  named `true.fit`.

## Updating to 0.52.0

0.52.0 changes three things. A key you leave out takes the value the CLI uses when you leave
out the same flag, wherever the two gave different answers for the same load. A BC is never
flown without the drag model you name: `drag_model` is now required with `bc`. And an input the
gem cannot read is refused, or named in a warning, where 0.51.1 answered it wrongly without a
word. The numbers below are from runs of 0.51.1 and 0.52.0 on the Quick Start load (168 gr
.308, G7 BC 0.223, 2650 fps, 1.5 in sight height, `auto_zero` at 100 yd, 10 mph from 90°,
72 °F / 29.31 inHg / 50 % / 600 ft), with one key changed as stated. The gem's own changes
come first; the engine's, which this gem now links, follow under "Engine 0.52.0".

**What moves.**
- **`max_range_yards` left out is 1000 yd** (it was 1000 m, 1093.6 yd), as the CLI. The Quick
  Start prints `Max range: 1000.0 yd` (was 1093.6), a time of flight of 1.790 s (was 2.056) and
  an impact velocity of 1082.3 fps (was 1035.3). The points up to 1000 yd do not move (drop at
  1000 yd 427.88 in both).
- **No `atmosphere` hash flies 59 °F and 29.92 inHg** (1013.21 hPa), the CLI's imperial
  default and the same air as an empty `atmosphere` hash. It flew 1013.25 hPa. The Quick Start
  load without its `atmosphere` drops 444.6734 in at 1000 yd (was 444.6913).
- **`twist_rate_inches` left out is the CLI's twist**: the Miller twist that gives the bullet a
  stability of 2.0 from its diameter, weight and muzzle velocity, 1:11.66 for the Quick Start
  bullet. It was 1:10. The twist acts only through the spin effects: with
  `use_enhanced_spin_drift` the Quick Start bullet drifts 11.468 in at 1000 yd (was 14.027).
- **The powder model reads the shot's air.** `atmosphere.temperature_f` never reached it: it
  always read 59 °F. And its two defaults are the CLI's: `powder_temp_sensitivity` left out is
  0.54864 m/s per °C, which is 1 fps per °F (it was 0, so switching the model on alone did
  nothing), and `powder_temp_f` left out is 70 °F (it was 59). At the Quick Start's 72 °F the
  muzzle velocity is now:

  | Powder keys | 0.51.1 | 0.52.0 |
  |---|---|---|
  | `use_powder_sensitivity` alone | 2650.000 fps | 2652.000 fps |
  | that, `powder_temp_sensitivity` 0.54864 and `powder_temp_f` 59 | 2650.000 fps | 2663.000 fps |
  | `powder_temp_curve` `[[32, 2600], [100, 2700]]` | 2639.706 fps (read at 59 °F) | 2658.824 fps (read at 72 °F) |

  Note the unit of `powder_temp_sensitivity`: m/s per °C, not fps per °F.
  `monte_carlo` with no `atmosphere` hash flies 59 °F air, so there `use_powder_sensitivity`
  alone now takes 11 fps off: a level Quick Start trial with every spread at 0 and no
  `atmosphere` ends at 430.27 yd at 1839.6 fps, the same as a stated 2639 fps (in 0.51.1 it
  was the same as 2650 fps).
- **`auto_zero` and `calculate_zero_angle` move with it**: they solve the zero at the velocity
  the powder model gives in the shot's air, as the CLI's `trajectory --auto-zero` does. The
  Quick Start load with `use_powder_sensitivity` and `powder_temp_f` 32 (a velocity measured at
  32 °F) leaves the muzzle at 2690.0 fps in its 72 °F air (was 2650.0) and zeroes at 600 yd at
  19.5254 MOA (was 20.1627).
- **`auto_zero` solves its zero on a level range with Coriolis off**, then flies the whole
  shot at that angle, as the CLI's `trajectory --auto-zero` and the browser terminal do. 0.51.1
  solved it with Coriolis on, so a Coriolis shot came out zeroed against part of its own
  Coriolis deflection. The Quick Start load with `enable_coriolis`, `latitude_degrees` 45 and
  `shot_direction_degrees` 90 now drops 15.063 in at 300 yd, 101.141 in at 600 yd and
  425.057 in at 1000 yd (was 15.129, 101.273 and 425.277). An inclined shot does not move,
  because the engine's zero already ignored the slope: 20° uphill drops 13.717, 94.730 and
  401.195 in, in both. `calculate_zero_angle` now leaves Coriolis out of the zero too: that is
  the engine's change (see "Engine 0.52.0").
- **`monte_carlo` flies the CLI's `monte-carlo` geometry** when the hash leaves it out: the bore
  1.5 m above the ground and the ground at 0, so a trial ends where it lands. It flew a bore at
  0 with the ground 100 m below it. A target past the point where the shots land is now missed
  by every trial, as in the CLI: the 0.51.1 Monte Carlo example below (a level bore and a
  1000 yd target) now reports 0 %, so the example now flies the zero angle.
- **`monte_carlo` reads the shot's `atmosphere` hash, its `wind` hash and `auto_zero`**, as
  `solve` does. 0.51.1 accepted all three and flew 59 °F / 1013.25 hPa / 50 % air at sea
  level, no wind and the stated muzzle angle. A pressure left out of the `atmosphere` hash is
  1013.25 hPa here, the CLI's `monte-carlo` air (`solve` takes 29.92 inHg). With every spread
  at 0, a Quick Start trial now ends at:

  | Quick Start keys given | 0.51.1 | 0.52.0 |
  |---|---|---|
  | none of the three (a level bore) | 1997.15 yd at 741.7 fps | 431.94 yd at 1845.8 fps |
  | its `atmosphere` | 1997.15 yd at 741.7 fps | 434.06 yd at 1872.0 fps |
  | its `atmosphere` and a 10 mph headwind (from 0°) | 1997.15 yd at 741.7 fps | 433.44 yd at 1865.8 fps |
  | all three: `auto_zero`, 10 mph from 90°, its `atmosphere` | 1997.15 yd at 741.7 fps | 494.07 yd at 1775.5 fps |

  The first row is the geometry alone. `ranges_yards` and `impact_velocities_fps` move with it.
- **A `nil` true/false key is the key's default.** 0.51.1 read `nil` as false, so
  `"use_rk4" => nil` flew Euler: the Quick Start load dropped 428.541 in at 1000 yd. It now
  flies the default adaptive RK45 and drops 427.879 in, the same as leaving the key out. The
  same holds for `use_adaptive_rk45` and `is_right_twist`, whose default is true; for every
  other true/false key `nil` was already its default, false.
- **`wind_shear_model` flies the model it names, in any letter case.** It takes the CLI's
  `--wind-shear-model` names and aliases: `none`; `logarithmic`; `power_law`, `power-law`,
  `powerlaw` and `exponential`; `ekman_spiral`, `ekman-spiral` and `ekman`; `custom_layers`,
  `custom-layers` and `custom`. 0.51.1 passed the string to the solver as given, which read
  only the lower-case snake-case names and the bare aliases and flew every other string as the
  power law. So a capital letter or a kebab-case alias now flies a different model: the Quick
  Start bullet lofted 5° with a 10 mph wind from 90° (bore 60 in up, no `atmosphere` hash,
  shear on) drifted -1026.749 in where it landed with `"Logarithmic"` or `"None"` (the power
  law); it now drifts -1039.240 in with `"Logarithmic"` (as `"logarithmic"`) and -826.842 in
  with `"None"` (no shear). The lower-case snake-case names and bare aliases of those three
  fly as before. The Ekman and custom-layer names, however spelled, now fly the model they name
  (see "Engine 0.52.0"). Shear acts only once the bullet climbs
  well above the bore, so a flat shot moves under none of the models: the Quick Start shot
  drifts -115.784 in at 1000 yd with each, shear on or off.
- No `drag_model` string moves: the strings 0.51.1 read (`G1`, `G7`, `G8`, any letter case) are
  read the same way.

**What is new.**
- `drag_model` takes every model the CLI's `--drag-model` does: `G2`, `G5`, `G6`, `GI`, `GS`
  and `RA4` too, in any letter case. They raised `ArgumentError`.
- **A key a function does not read is named.** Each function warns (`Kernel#warn`, on
  `$stderr`) once for every key in its hash that it does not read, with the nearest key it does
  read within two edits, and then runs as before; nothing raises for an unknown key. Keys inside
  `wind`, `atmosphere` and `bc_segments_data` entries are checked too, a Symbol key is named as
  one, and `monte_carlo` says when a shot key sits beside `base_inputs` instead of inside it:

  ```
  BallisticsEngine.solve ignores key "twist_rate_inchs" (did you mean "twist_rate_inches"?)
  BallisticsEngine.solve ignores key :drag_model (keys are strings: did you mean "drag_model"?)
  BallisticsEngine.solve ignores key "temprature_f" in "atmosphere" (did you mean "temperature_f"?)
  BallisticsEngine.calculate_zero_angle ignores key "max_range_yards"
  BallisticsEngine.monte_carlo ignores key "muzzle_velocity_fps" (with "base_inputs" given, the shot's keys go inside it)
  ```

  Code that passes one hash to every function now sees the keys a function has no use for:
  `calculate_zero_angle` reads no `max_range_yards`, `auto_zero` or `muzzle_angle_degrees`.
- The API reference below now states every default and which ones match the CLI.

**Fixed and new.**
- **`ekman_spiral` and `custom_layers` are flown; they were silent no-ops.** 0.51.1 accepted both names and flew the
  wind exactly as entered, bit-identical to `"none"`. Now (CLI numbers, reproduced by `solve`; 168 gr, G1 0.475,
  2700 fps, 10 mph crosswind from 90 degrees, 60 in bore, launched at 2 degrees, lateral at 1200 yd in yards):
  none -4.4077, power_law -4.6462, logarithmic -4.6824, ekman_spiral at latitude 45 or -45 -4.6824 (was -4.4077), and
  two layers (10 mph at 0 ft, 20 mph at 100 ft) -6.4038 (was not expressible).
  - `ekman_spiral` is a two-layer neutral boundary layer: bit-identical to `logarithmic` below about 100 m, an Ekman
    spiral above it that veers in the north and backs in the south. A flat shot never leaves the surface layer, so it
    reads as `logarithmic`. Launched at 10 degrees to 2500 yd into a 10 mph headwind (`"direction_degrees" => 0`) the
    lateral is 0.0 under `logarithmic`, -1.2951 at `latitude_degrees` 45 and +1.2951 at -45; in the 10 mph crosswind
    the same shot reads -20.5197 (none), -28.6143 (logarithmic), -29.914 (latitude 45) and -30.0967 (latitude -45).
    It needs `latitude_degrees` at least 5 degrees from the equator; Coriolis need not be on, and
    `calculate_zero_angle` and `auto_zero` keep the latitude for it while leaving the Coriolis effect out of the zero.
- **Wind segments with shear now get the shear.** `solve` with `wind_segments` dropped the shear model: with
  `enable_wind_shear` on, `power_law`, `logarithmic` and `ekman_spiral` all flew the segments' wind as entered, the
  same as `"none"`. It now applies the shear to each segment's wind, read as the wind at 10 m. The CLI refuses
  `--wind-segment` with shear, so there is no CLI number to match. From a run of 0.51.1 against this release (168 gr,
  G1 0.475, 2700 fps, launched at 2 degrees, lateral at 1200 yd in yards, no `atmosphere` hash):
  - `[[10, 90, 3300]]`, 10 mph from 90 degrees for the whole flight: -4.4088 under every model before; now -4.6464
    under `power_law` and -4.6825 under `logarithmic` (and `ekman_spiral`, which a shot this flat reads as
    `logarithmic`).
  - `[[10, 90, 600], [20, 90, 3300]]`: -5.9526 before; now -6.3563 under `power_law` and -6.4164 under `logarithmic`.

  Shear off or `"none"` reads -4.4086 and -5.9523. That 0.0002 to 0.0003 yd is the 29.92 inHg air default above,
  not the shear: this release flown at 1013.25 hPa gives -4.4088 and -5.9526. Code that turned shear on beside wind
  segments and relied on it doing nothing should turn it off.
- **New input `wind_layers`** (`solve`, `calculate_zero_angle`, `monte_carlo`): an array of
  `{"height_feet" => ..., "speed_mph" => ..., "direction_degrees" => ...}` hashes (feet above the ground, mph, the
  direction the wind comes FROM on the `wind` hash's scale), flown with `"wind_shear_model" => "custom_layers"`. The
  layers are the wind, interpolated linearly in components between their heights and held beyond them; one layer
  flies as a constant wind of its speed exactly (-4.4077 yd above).

**Newly erroring calls.**
- **A `bc` without its `drag_model` raises `ArgumentError`** in every function that takes
  `bc`: `solve`, `calculate_zero_angle` and `monte_carlo` (at the top level or inside
  `base_inputs`). A `drag_model` of `nil` counts as left out. The message:

  ```
  bc 0.223 was given without drag_model; a BC means nothing without the drag model it was published for, so pass drag_model (g1, g2, g5, g6, g7, g8, gi, gs or ra4).
  ```

  0.51.1 read such a BC as a G7 BC. Pass the model the BC was published for;
  `"drag_model" => "G7"` gives back exactly what 0.51.1 flew. The `bc_segments` and
  `bc_segments_data` BCs fly under that same `drag_model`. No drag model is assumed anywhere in
  the gem. The CLI is unchanged: its `-b` without `--drag-model` is a G1 BC, so to match a CLI
  run that left the flag out, pass `"drag_model" => "G1"`.
- **`bridge_call` refuses a card request that gives a BC without its model.** A
  `card.come_ups`, `card.range_table` or `card.wind` request with a `ballistic_coefficient` and
  no `drag_model` (or `null`) answers in band, as the bridge does every failure:
  `{"api_version":1,"engine_version":"0.52.0","error":{"code":"invalid_request","message":"ballistic_coefficient 0.475 was given without drag_model; a BC means nothing without the drag model it was published for, so pass drag_model (g1, g2, g5, g6, g7, g8, gi, gs or ra4)."},"ok":false}`.
  The engine's card service reads a missing `drag_model` as G7 so that stored cards reprint;
  the gem refuses before it gets there. `bridge_call` still never raises. The bridge's other
  commands that take a BC (`solve`, `profile.*`, `true.*`) already required `drag_model`.
- A `bc_segments_data` hash entry with neither `bc` nor `bc_value` raises `ArgumentError`. It
  flew a BC of 0: the trajectory stopped 0.055 yd out after 100 s.
- **A `wind_shear_model` that names no model raises `ArgumentError`**, worded as the CLI's
  refusal: `invalid value 'power_lw' for 'wind_shear_model' [possible values: none,
  logarithmic, power_law, ekman_spiral, custom_layers]`. Every name and alias the CLI's
  `--wind-shear-model` takes is still taken (see "What moves" for the ones that now fly as
  what they name); a typo such as `"power_lw"`, `"log"` or `"power law"` flew as `power_law`
  in 0.51.1 and now raises. `calculate_zero_angle` and `monte_carlo` refuse the same strings.
- **A true/false key takes `true`, `false` or `nil`** (`nil` is the default). Anything else
  raises `ArgumentError`: `invalid value "false" for 'auto_zero' [possible values: true,
  false]`. 0.51.1 read Ruby truthiness, so the string `"false"`, `0` and `"no"` were true: the
  Quick Start load with `"auto_zero" => "false"` flew auto-zeroed (drop at 600 yd 102.032 in,
  as with `true`).
- **`monte_carlo` refuses the keys its engine cannot fly**: `max_range_yards`,
  `time_step_seconds` and `wind_segments` raise `ArgumentError`, for example
  `monte_carlo cannot take 'wind_segments': every trial flies one base wind; give it as
  "wind"`. 0.51.1 accepted and ignored them. A base wind given both as `wind` and as
  `base_wind_speed_mph` / `base_wind_direction_degrees` raises too.
- A `drag_model` that is not a model still raises `ArgumentError`, now worded as the CLI's
  refusal: `invalid value 'G9' for 'drag_model' [possible values: g1, g2, g5, g6, g7, g8, gi,
  gs, ra4]` (it said `Invalid drag_model, must be G1, G7, or G8`). No string that was read is
  refused.
- In a sweep of 1,200 calls (`solve`, `calculate_zero_angle` and `monte_carlo`; 1200 to
  3200 fps, BC 0.15 to 0.5, zero 100 to 2500 yd, with and without `drag_model`, sampling, spin
  drift, powder at -20 °F, 9000 ft), the 600 calls without `drag_model` all raise the
  `ArgumentError` above (0.51.1 ran 587 of them as G7). The 600 with `"drag_model" => "G7"` do
  exactly what they did in 0.51.1: 587 run, and the same 13 raise "Unable to find zero angle"
  for a 2,500 yd zero the bullet cannot reach.

### Engine 0.52.0

The gem links engine 0.52.0 (0.51.1 linked 0.51.0). These are the engine's changes a caller of
this gem can reach, through `solve`, `calculate_zero_angle`, `monte_carlo` or `bridge_call`;
the engine's CHANGELOG has the rest, which belong to its CLI and browser terminal. Numbers are
from runs of 0.51.1 and 0.52.0, or are the engine CHANGELOG's own for the same request.

**What moves.**
- **Every zero leaves out the shot's Coriolis.** A rifle is zeroed once and carried to every
  shot, so the Earth's rotation belongs to the shot. `calculate_zero_angle` with
  `enable_coriolis` on zeroed with Coriolis; it now zeroes without it, as `auto_zero` and the
  CLI do. The Quick Start load with Coriolis at 45° N, shot due East, zeroes at 3.923698 MOA at
  100 yd (was 3.902715) and 20.162718 MOA at 600 yd (was 20.021088), the same as with Coriolis
  off. `bridge_call`'s `solve` with `effects.coriolis` and a `shot.zero_distance_m` moves the
  same way: for a .308 168 gr G1 0.475 at 2700 ft/s with a 2 in sight, zeroed at 100 yd and
  shot East at 45° N in ICAO sea-level air, its zero moves from 0.0713400° to 0.0716897° and
  its drop from 13.339 to 13.273 in at 300 yd and from 93.193 to 93.061 in at 600 yd (engine
  CHANGELOG). Shot North or South it does not move, and nothing without Coriolis moves.
  `true.wind` with a latitude and shot direction moves by about 1e-7 mph at 1000 yd.
- **`bridge_call`'s `solve` zeroes an inclined shot on a level range.** A request with a
  nonzero `shot.shooting_angle_rad`, a `zero_distance_m` and no `target_height_m` now zeroes
  the rifle level and flies the shot inclined, as the CLI's `trajectory --auto-zero
  --shooting-angle` does. It searched the inclined shot against a level line of sight, which
  cancelled the incline: for a .308 175 gr G7 0.243 at 807.72 m/s with a 0.05 m sight and a
  100 m zero, `shooting_angle_rad` 0.3 solved a muzzle angle of -0.2987 rad and a drop of
  30.9 m at the zero. It now solves 0.0012939 rad and passes 3.6 mm above the sight line at
  100 m (engine CHANGELOG). The new `shot.zero_frame` (`"world"`) keeps the old search. A
  stated `target_height_m`, a supplied `muzzle_angle_rad` and level shots do not move, and
  neither does the hash `solve`, whose `auto_zero` already zeroed level.
- **A card counts clicks only when the axis is in `clicks`.** `card.come_ups`,
  `card.range_table` and `card.wind` quantized an axis to whole clicks whenever a graduation
  came with the request, whatever its unit: a MIL card with `elevation_click_value` `"0.1mil"`
  (2650 fps, G7 0.262, 175 gr, 0.308 in, 1.5 in sight, 100 yd zero) printed 6, 14, 23 and 33
  at 200, 300, 400 and 500 yd, and now prints 0.578, 1.373, 2.291 and 3.325 MIL, the CLI's
  `come-ups` values (engine CHANGELOG). A malformed graduation is still refused.
- **A card's zero-set windage correction is dialed the way it says.**
  `zero_set_windage_bias_mil` (positive = dial RIGHT more) was added to the windage of
  `card.range_table` and `card.wind`, which carry the drift's sign, so it moved them the wrong
  way; it is now subtracted. The load above in a 10 mph wind from 90° with
  `zero_set_windage_bias_mil` 0.1 reads -0.705 MIL at 300 yd (was -0.505; -0.605 without the
  correction). Elevation does not move.
- **`true.dsf` flies on past the ground.** The flight a DSF point is derived from stopped where
  the bullet fell 60 in below the bore, so transonic ranges were refused as out of reach: for a
  2800 fps .308, G7 0.25, 175 gr, with a 1.5 in sight and a 100 yd zero, points at 600, 900 and
  1100 yd failed with `trajectory does not reach 600 yd (solved to 527 yd)`. The flight now
  runs to the solve envelope (1000 yd, or 5 % past a farther observation): 600 and 900 yd are
  refused only as supersonic (Mach 1.60 and 1.23), and 1100 yd derives a point (Mach 1.01)
  (engine CHANGELOG). A point that derived before derives the same values.

**What is new.**
- `card.wind` in `clicks` takes `windage_click_value` alone; it refused that ("adjustment_unit
  'clicks' requires elevation_click_value"). With `"0.25moa"` the load above prints -1/-3,
  -3/-5, -4/-8, -6/-11 and -7/-15 clicks for 5 and 10 mph at 100 to 500 yd.
- `shot.zero_frame` in a `bridge_call` `solve` request (`"level"` or `"world"`), above.

**Newly erroring calls.**
- **`ekman_spiral` without a latitude, `custom_layers` without layers, and layers beside a wind.** With
  `enable_wind_shear` on, `solve`, `calculate_zero_angle` and `monte_carlo` raise `RuntimeError` with the engine's
  message for: `ekman_spiral` with no `latitude_degrees`, or one within 5 degrees of the equator; `custom_layers`
  with no `wind_layers`; `wind_layers` beside a nonzero `wind` speed or `wind_segments`, or with another model; two
  layers at one height. An unknown model name raises `ArgumentError` (this gem already refused those). With
  `enable_wind_shear` off the names are taken and apply nothing, as before. `bridge_call`'s `solve` refuses the same
  as an `invalid_value` (`atmosphere.latitude_rad` for Ekman), and its `wind_shear_model_not_modeled` warning is gone.

## Updating from 0.51.0

**What moves.** `BallisticsEngine.calculate_zero_angle` took `target_height_inches` as the height
of the aim point above the bore, so the default of 0 zeroed on the bore line, one sight height
below the line of sight. It now treats it as an offset from the line of sight (positive up), and
the default 0 zeroes on the line of sight, as the CLI's `ballistics zero` does. Any code that
used the default gets a larger angle and a bullet that flies higher.

For a 175 gr, 2650 fps, 0.308 in bullet with a 1.5 in sight height zeroed at 100 yd:

| Load | 0.51.0 zero angle | 0.51.1 zero angle |
|---|---|---|
| G7, BC 0.262 | 0.720215 mrad | 1.136780 mrad |
| G1, BC 0.505 | 0.720215 mrad | 1.138306 mrad |

Flown at those angles (G7), the bullet lands 1.50 in higher at 100 yd, 4.50 in higher at 300 yd
and 9.00 in higher at 600 yd. To get the old angle back, pass
`"target_height_inches" => -sight_height_inches`.

Nothing else moves: `solve` without `auto_zero` returns exactly the numbers 0.51.0 did.

**What is new.**
- `"auto_zero" => true` on `solve`: zeroes on the line of sight at `zero_distance_yards` and
  flies that angle, as the CLI's `trajectory --auto-zero` does. A non-zero `muzzle_angle_degrees`
  wins over it.
- `drop_inches` on every point of `solve`: inches below the line of sight. `y` is unchanged and
  is not a "drop" (the old example printed it under that label): it is the height in yards on
  a scale where the muzzle sits at `muzzle_height_inches` (0 by default).

**Newly erroring calls.** None: no existing key changes meaning except the zero target height
above, and `solve` without `auto_zero` cannot fail where it did not before. Zeroing on the line
of sight raised no new non-convergence in a 1,152-case sweep of velocity, BC, zero distance
(10 to 2,500 yd), sight height and drag model.

## Features

- **4-DOF Trajectory Modeling** - Complete trajectory calculations with realistic physics
- **Multiple Drag Models** - G1, G2, G5, G6, G7, G8, GI, GS and RA4 ballistic coefficients
- **Wind Deflection** - Accurate wind drift calculations
- **Atmospheric Effects** - Temperature, pressure, humidity, and altitude compensation
- **Unit Conversion** - Automatic handling of imperial/metric conversions
- **High Performance** - Rust-based calculations for maximum speed
- **JSON Command Bridge** - `bridge_call` reaches every engine command (solve, dope
  cards, profiles, truing) through one versioned JSON envelope

## Installation

Add this line to your application's Gemfile:

```ruby
gem 'ballistics-engine'
```

And then execute:

```bash
$ bundle install
```

Or install it yourself as:

```bash
$ gem install ballistics-engine
```

## Quick Start

The API is hash-in / hash-out — pass a hash of imperial-unit parameters, get a hash back.

```ruby
require 'ballistics_engine'

# 168gr .308
inputs = {
  "bc"                     => 0.223,   # G7 BC
  "bullet_weight_grains"   => 168.0,
  "muzzle_velocity_fps"    => 2650.0,
  "bullet_diameter_inches" => 0.308,
  "bullet_length_inches"   => 1.2,
  "sight_height_inches"    => 1.5,
  "zero_distance_yards"    => 100.0,
  "drag_model"             => "G7"     # the BC's model, required with bc: G1 G2 G5 G6 G7 G8 GI GS RA4
}

# With a 10 mph crosswind
result = BallisticsEngine.solve(inputs.merge(
  # Zero on the line of sight at zero_distance_yards, then fly (as the CLI's
  # `trajectory --auto-zero` does). Without it the bullet flies muzzle_angle_degrees, a level bore by default.
  "auto_zero"  => true,
  "wind"       => { "speed_mph" => 10.0, "direction_degrees" => 90.0 },
  # Readings: pass the ones you have and leave the rest out (see "Atmosphere" below).
  "atmosphere" => { "temperature_f" => 72.0, "pressure_inhg" => 29.31,
                    "humidity_percent" => 50.0, "altitude_feet" => 600.0 }
))

puts "Max range:       #{result['max_range_yards'].round(1)} yd"
puts "Time of flight:  #{result['time_of_flight'].round(3)} s"
puts "Impact velocity: #{result['impact_velocity_fps'].round(1)} fps"
result["points"].each_slice(20).map(&:first).each do |p|
  puts "  range #{p['x'].round(1)}yd  drop #{p['drop_inches'].round(2)}in  vel #{p['velocity_fps'].round(1)}fps"
end
```

Each point's `y` is the height in yards on a scale where the muzzle sits at
`muzzle_height_inches` (0 by default); it is not measured from the line of sight. `drop_inches` is the distance BELOW the line of sight (negative = above it), the sign of
the engine's sampled `drop_inches`; the line of sight is horizontal at
`muzzle_height_inches + sight_height_inches`. A bullet zeroed at 100 yd reads 0.00 there.

### Velocity-dependent BC (`bc_segments`)

Supply your own velocity:BC ladder (velocities in fps). The BC applies while the bullet's
current speed is in `[velocity_min_fps, velocity_max_fps)`:

```ruby
BallisticsEngine.solve(inputs.merge(
  "use_bc_segments"  => true,
  "bc_segments_data" => [
    { "velocity_min_fps" => 1800.0, "velocity_max_fps" => 4000.0, "bc" => 0.243 },
    { "velocity_min_fps" => 1500.0, "velocity_max_fps" => 1800.0, "bc" => 0.228 },
    { "velocity_min_fps" => 1200.0, "velocity_max_fps" => 1500.0, "bc" => 0.205 }
  ]
))
# Also accepts [vmin_fps, vmax_fps, bc] triples.
```

### Segmented wind (`wind_segments`)

Distance-keyed wind (independent of the velocity-keyed BC above) — e.g. downrange sensors:

```ruby
BallisticsEngine.solve(inputs.merge(
  # [speed_mph, angle_degrees, until_yards]  (angle 90 = from the right)
  "wind_segments" => [[5.0, 90.0, 150.0], [7.0, 90.0, 300.0], [9.0, 90.0, 1000.0]]
))
```

### Zero angle and Monte Carlo

```ruby
z = BallisticsEngine.calculate_zero_angle(inputs.merge("target_distance_yards" => 1000.0))
puts "zero: #{z['zero_angle_moa'].round(2)} MOA"

# monte_carlo zeroes at the target only if you ask (auto_zero zeroes at zero_distance_yards):
# fly the angle that zeroes at 600 yd, or a level bore lands on the ground (1.5 m below it)
# long before 600 yd and every trial misses.
z600 = BallisticsEngine.calculate_zero_angle(inputs.merge("target_distance_yards" => 600.0))
mc = BallisticsEngine.monte_carlo(inputs.merge(
  "muzzle_angle_degrees" => z600["zero_angle_degrees"],
  "num_simulations"      => 1000,
  "velocity_std_dev_fps" => 10.0,
  "bc_std_dev"           => 0.01,
  "target_distance_yards"=> 600.0
))
puts "hit probability: #{(mc['hit_probability'] * 100).round(1)}%"   # about 14 %: 12 to 16 % in 95 calls of 100 (fresh randomness each call)
```

## API Reference

All functions live on the `BallisticsEngine` module and take a single hash with **string
keys** in imperial units. A key a function does not read changes nothing and is named in a
warning (see "Warnings" below); only the eight marked required are needed.
A key left out takes the default listed below. "As the CLI" marks a default that is what the
`ballistics` CLI uses when the same flag is left out (imperial units); where the two differ,
the CLI's is given.

### `BallisticsEngine.solve(hash) => hash`

**Required:** `bc`, `drag_model`, `bullet_weight_grains`, `muzzle_velocity_fps`,
`bullet_diameter_inches`, `bullet_length_inches`, `sight_height_inches`, `zero_distance_yards`.

**`plastic_tip_length_inches`** (optional, 0 = no tip) is the length of a plastic tip, which is
part of `bullet_length_inches` (the whole length, tip included). A tip applies the Courtney &
Miller (2012) correction: the bullet's moment of inertia is that of its metal length
`bullet_length_inches - plastic_tip_length_inches`, so its Sg rises (the spin-drift and
yaw-of-repose physics read it, and so does `stability`). `solve`, `auto_zero`,
`calculate_zero_angle`, `monte_carlo` and `stability` take it. A tip that is negative, not a
number, as long as the bullet or longer, raises `ArgumentError` (`plastic_tip_length_inches =
1.5 in with bullet_length_inches = 1.4 in: the plastic tip must be shorter than the bullet (its
length includes the tip)`).

**`bc` and `drag_model`.** A BC means nothing without the drag model it was published for, so
the two come together: a `bc` without a `drag_model` (or with `nil`) raises `ArgumentError`
(`bc 0.223 was given without drag_model; a BC means nothing without the drag model it was
published for, so pass drag_model (g1, g2, g5, g6, g7, g8, gi, gs or ra4).`). `drag_model` is
any of G1, G2, G5, G6, G7, G8, GI, GS and RA4, in any letter case, as the CLI's
`--drag-model`; anything else raises `ArgumentError`. The `bc_segments` and `bc_segments_data`
BCs fly under the same model. The gem assumes no model; the CLI's `-b` without `--drag-model`
is G1, so pass `"drag_model" => "G1"` to match such a CLI run.

**`zero_distance_yards` and `auto_zero`.** By default `solve` flies `muzzle_angle_degrees`
as given (0 = a level bore) and does not use `zero_distance_yards` to aim. With
`"auto_zero" => true` and a `muzzle_angle_degrees` of 0, it first solves the angle that zeroes on
the line of sight at `zero_distance_yards`, in the same wind and atmosphere as the flight, and
flies that. The zero is solved on a level range with Coriolis off, as the CLI's `trajectory
--auto-zero` solves it: `shooting_angle_degrees`, `enable_coriolis`, `latitude_degrees` and
`shot_direction_degrees` are set aside for the zero, and the whole shot then flies at that
angle with them. A non-zero `muzzle_angle_degrees` wins: it is flown as given and nothing is
solved. A zero that cannot be found raises `RuntimeError`.

**True/false keys** take `true`, `false` or `nil`; `nil` is the default listed below. Anything
else raises `ArgumentError` (`invalid value "false" for 'auto_zero' [possible values: true,
false]`): a string `"false"` or a `0` is not read as false.

**Points.** `points` entries carry `time`, `x`, `y`, `z` (yards; `y` starts at the
muzzle height, 0 by default), `velocity_fps`, `energy_ftlbs` and `drop_inches` (inches below the line of sight at
`muzzle_height + sight_height`; negative = above it).

**Optional keys and their defaults:**

| Key | Default |
|---|---|
| `muzzle_angle_degrees` | 0, a level bore, flown as given, as the CLI's `trajectory` without `--auto-zero` |
| `auto_zero` | false (see above) |
| `shooting_angle_degrees`, `azimuth_angle_degrees` | 0, as the CLI |
| `twist_rate_inches` | the Miller twist that gives the bullet a stability of 2.0 from its diameter, weight and muzzle velocity (1:11.66 for the Quick Start bullet), as the CLI. It acts only through the spin effects. |
| `is_right_twist` | true, as the CLI |
| `muzzle_height_inches` | 0. The CLI's bore is 60 in above the ground. |
| `ground_threshold_yards` | -109.36 (100 m below a bore at 0): the flight never stops at the ground. The CLI stops at the ground (0, 60 in below its bore) unless `--ignore-ground-impact`; pass `"muzzle_height_inches" => 60.0, "ground_threshold_yards" => 0.0` to fly that. |
| `target_height_inches` | 0 |
| `max_range_yards` | 1000, as the CLI |
| `time_step_seconds` | 0.001, as the CLI. The default adaptive RK45 integrator chooses its own steps and ignores it. |
| `use_rk4`, `use_adaptive_rk45` | true and true: adaptive RK45, as the CLI. `use_adaptive_rk45` false is fixed-step RK4; `use_rk4` false is Euler. |
| `wind` | no wind. In the hash, `speed_mph` 0 and `direction_degrees` 0 (wind FROM, 0 = a headwind, 90 = from the right), as the CLI's `trajectory`. |
| `wind_segments` | none: `[[speed_mph, angle_degrees, until_yards], ...]` |
| `atmosphere` | none, the same as `{}`: 59 °F, 1013.25 hPa (29.92126 inHg, absolute station pressure), 50 % humidity, 0 ft, as the CLI. See "Atmosphere readings" below. |
| `enable_coriolis` | false; needs `latitude_degrees` (none) and takes `shot_direction_degrees` (0 = north), as the CLI. Without `latitude_degrees` it raises `ArgumentError`, as the CLI's `--enable-coriolis` without `--latitude` exits 1. |
| `enable_advanced_effects`, `enable_magnus`, `enable_aerodynamic_jump`, `use_enhanced_spin_drift`, `use_form_factor`, `enable_pitch_damping`, `enable_precession_nutation`, `enable_wind_shear` | false, as the CLI |
| `use_cluster_bc` | false, as the CLI. It corrects a single G7 BC for velocity: with another `drag_model`, beside `use_bc_segments` or beside `bc_segments` it raises `ArgumentError`, as the CLI's `--use-cluster-bc` exits 1. |
| `wind_shear_model` | `"power_law"` when `enable_wind_shear` is true, `"none"` when it is false, as the CLI. A model you pass, `"none"` included, is used as given. It takes the CLI's names and aliases, in any letter case: `none`, `logarithmic`, `power_law` (`power-law`, `powerlaw`, `exponential`), `ekman_spiral` (`ekman-spiral`, `ekman`), `custom_layers` (`custom-layers`, `custom`); anything else raises `ArgumentError`. `ekman_spiral` needs `latitude_degrees` (at least 5 degrees from the equator) and `custom_layers` needs `wind_layers`, else `RuntimeError`. |
| `use_powder_sensitivity` | false, as the CLI |
| `powder_temp_sensitivity` | 0.54864, in **m/s per °C** (not fps per °F): 1 fps per °F, as the CLI |
| `powder_temp_f` | 70, the temperature the stated velocity was measured at, as the CLI |
| `powder_temp_curve` | none: `[[temp_f, velocity_fps], ...]`. It applies whether or not `use_powder_sensitivity` is set, as the CLI. |
| `powder_curve_temp_f` | the air temperature (`atmosphere.temperature_f`), as the CLI |
| `tipoff_yaw_degrees` | 0. The CLI has no tip-off yaw. |
| `tipoff_decay_distance_yards` | 50 (45.72 m; the engine's own default is 50 m). With no tip-off yaw it changes nothing. |
| `enable_trajectory_sampling` | false, as the CLI |
| `sample_interval_yards` | 10.94 (10 m), as the CLI |
| `use_bc_segments` | false; `bc_segments` = `[[mach, bc], ...]` and `bc_segments_data` (see above) none, as the CLI. With `use_bc_segments` and neither ladder, the engine estimates a velocity BC ladder from the bullet and flies it, as the CLI's `--use-bc-segments`. |
| `manufacturer`, `bullet_model`, `bullet_id`, `bullet_cluster` | none |

The powder model reads the shot's air temperature (`atmosphere.temperature_f`, 59 °F when
left out).

**Returns:** `max_range_yards`, `max_height_yards`, `time_of_flight`, `impact_velocity_fps`,
`impact_energy_ftlbs`, `points` (array of `{time, x, y, z, velocity_fps, energy_ftlbs,
drop_inches}` — x = range, y = height on the muzzle-height scale, z = windage, in yards; see
"Points" above). Present when enabled: `sampled_points`, `aerodynamic_jump`,
`angular_state`, `max_yaw_angle_rad`, `max_precession_angle_rad`, `min_pitch_damping`,
`max_pitch_damping`, `transonic_mach`.

`sampled_points` (with `enable_trajectory_sampling`) is an array of `{distance_yards,
drop_inches, wind_drift_inches, velocity_fps, energy_ftlbs, time, flags}`, one every
`sample_interval_yards`. `flags` names what happens there: `ZeroCrossing` marks the sample
nearest each crossing of the line of sight, `Apex` the sample highest above it, and
`MachTransition` the samples nearest where the bullet slows through Mach 1.2 and Mach 1.0.
With sampling, `solve` also returns `line_of_sight_crossings_yards`: the exact distances, in
yards and ascending, where the flight crosses the line of sight. The `ZeroCrossing` flags mark the
samples nearest them, so two crossings inside one sample interval (a zero just short of a
sample) are both found.

With `enable_pitch_damping`, `min_pitch_damping` is the most damped coefficient met in flight
and `max_pitch_damping` the least damped; a `max_pitch_damping` above 0 means the flight
crossed a band where pitch damping destabilizes the bullet.

#### Atmosphere readings

A `temperature_f` or `pressure_inhg` key in the `atmosphere` hash is a reading and flies
exactly as given, whatever its value and whatever the altitude. A real 59 °F or 29.92 inHg
at 5000 ft flies as 59 °F or 29.92 inHg. Leave a key out (or set it to `nil`) when you have
no reading. It then defaults to 59 °F / 1013.25 hPa, and above 1 m of altitude it flies the
ICAO standard air at `altitude_feet` instead (about 41 °F and 24.9 inHg at 5000 ft). No
`atmosphere` hash at all is the same as an empty one: sea level, 59 °F, 1013.25 hPa (29.92126
inHg) and 50 %, as the CLI's imperial defaults. (0.52.0 flew 29.92 inHg, 1013.21 hPa, as the
CLI then did; before 0.52.0 it flew 1013.25 hPa. To fly 29.92 inHg, pass it.)

Before engine 0.49.0 the binding could not tell the two apart. At any altitude above 1 m, a
temperature within 0.1 °C of 15 °C (58.82 to 59.18 °F) or a pressure within 0.5 hPa of
1013.25 hPa (about 29.906 to 29.936 inHg) was treated as omitted and replaced with standard
air, even when it was a real reading.

### `BallisticsEngine.stability(hash) => hash`

The Miller stability factor of a bullet at a twist, as the CLI's `stability` computes it.
Required: `bullet_weight_grains`, `bullet_diameter_inches`, `bullet_length_inches` (tip
included) and `twist_rate_inches`. Optional: `muzzle_velocity_fps` (2700, the CLI's),
`plastic_tip_length_inches` (0) and an `atmosphere` hash of `temperature_f`, `pressure_inhg` and
`altitude_feet` (a reading flies as given; one left out is the ICAO standard air at the altitude,
as in `solve`; the correction is dry, so `humidity_percent` is not read and is warned about).

```ruby
BallisticsEngine.stability(
  "bullet_weight_grains" => 178.0, "bullet_diameter_inches" => 0.308,
  "bullet_length_inches" => 1.40, "twist_rate_inches" => 10.0, "muzzle_velocity_fps" => 2650.0,
  "plastic_tip_length_inches" => 0.12)
# => {"stability_factor"=>2.0496..., "status"=>"Fully Stable",
#     "min_twist_sg_1_5_inches"=>11.689..., "min_twist_sg_1_0_inches"=>14.316...,
#     "twist_rate_inches"=>10.0, "bullet_length_inches"=>1.4,
#     "plastic_tip_length_inches"=>0.12, "muzzle_velocity_fps"=>2650.0}
```

`stability_factor` is not rounded (the CLI prints 2.05). `status` is "Fully Stable" from Sg 1.5,
"Marginally Stable" from 1.0 and "UNSTABLE" below. `min_twist_sg_1_5_inches` and
`min_twist_sg_1_0_inches` are the slowest twists that keep Sg at 1.5 and 1.0.

### `BallisticsEngine.bridge_call(request_json) => String`

Raw pass-through to the engine's versioned JSON command bridge: one full request
envelope in as a String, one full response envelope out as a String. Nothing is parsed
and nothing is raised — the bridge never panics and reports every failure in band as
`{"ok":false,"error":{...}}`, so the caller owns the envelope.

```ruby
require "json"

def bridge(command, request)
  JSON.parse(BallisticsEngine.bridge_call(
    JSON.generate("api_version" => 1, "command" => command, "request" => request)
  ))
end

bridge("meta.version", {})
# => {"ok"=>true, "api_version"=>1, "engine_version"=>"0.53.0",
#     "command"=>"meta.version", "result"=>{"engine_version"=>"0.53.0"}}

# Every command reachable in this build:
bridge("meta.capabilities", {})["result"]["commands"]
# => ["meta.capabilities", "meta.version", "solve", "atmosphere.density_altitude",
#     "card.come_ups", "card.range_table", "card.wind", "profile.validate",
#     "profile.normalize", "reticle.catalog", "reticle.describe", "reticle.hold",
#     "reticle.holds", "reticle.import", "true.fit", "true.wind", "true.tall_target",
#     "true.dsf", "true.plan", "true.dial_plan", "bc5d.info"]
```

`command` is one of the names `meta.capabilities` reports; `request` is that command's
own document. `solve` takes a [solve-json v1](https://github.com/ajokela/ballistics-engine/blob/main/docs/SOLVE_JSON_V1.md)
document — strict SI units, unknown fields rejected with a JSON path — and is the only
way to reach fields the hash API above has no key for, such as
`atmosphere.pressure_reference` (QNH altimeter settings) and
`corrections.bc5d_table_path`:

```ruby
r = bridge("solve", {
  "schema_version" => 1,
  "projectile" => { "mass_kg" => 0.01134, "diameter_m" => 0.00782,
                    "drag_model" => "G7", "ballistic_coefficient" => 0.243 },
  "rifle"      => { "muzzle_velocity_mps" => 823.0, "sight_height_m" => 0.05 },
  "shot"       => { "max_range_m" => 1000.0, "zero_distance_m" => 100.0 },
  "atmosphere" => { "altitude_m" => 1200.0, "pressure_pa" => 101_325.0,
                    "pressure_reference" => "qnh" },
  "wind"       => { "speed_mps" => 4.4704, "direction_from_rad" => Math::PI / 2 },
  "solver"     => { "method" => "rk45" },
  "effects"    => { "wind_shear_model" => "power_law" },
  "sampling"   => { "interval_m" => 100.0 }
})
r["ok"]                                   # => true
r["result"]["samples"].last["windage_m"]  # => -2.7677...
```

One request is answered by the gem, not the engine: a `card.come_ups`, `card.range_table` or
`card.wind` request with a `ballistic_coefficient` and no `drag_model` (or `null`). The
engine's card service would fly that BC as G7, so that stored cards reprint; a BC is never
flown without the model you name, so the gem answers in band, in the bridge's own shape:

```ruby
bridge("card.range_table", { "muzzle_velocity" => 2700.0, "ballistic_coefficient" => 0.475,
                             "mass" => 168.0, "diameter" => 0.308, "zero_distance" => 100.0,
                             "start" => 100.0, "end" => 1000.0, "step" => 100.0 })
# => {"api_version"=>1, "engine_version"=>"0.53.0",
#     "error"=>{"code"=>"invalid_request", "message"=>"ballistic_coefficient 0.475 was given
#     without drag_model; a BC means nothing without the drag model it was published for, so
#     pass drag_model (g1, g2, g5, g6, g7, g8, gi, gs or ra4)."}, "ok"=>false}
```

Add `"drag_model" => "g7"` (in any letter case) and the engine answers. The bridge's other commands that take a BC (`solve`, `profile.*`, `true.*`) require
`drag_model` themselves.

The `pdf` / `card.pdf` and `profile.import_a7p` commands are compiled out of this gem
(it builds the engine with `default-features = false`); `meta.capabilities` lists only
what this build can actually run.

### `BallisticsEngine.calculate_zero_angle(hash) => hash`

Same bullet keys as `solve` (`bc` and `drag_model` among the required), plus **required**
`target_distance_yards` (and optional `target_height_inches`, `wind`, `atmosphere`; atmosphere
readings work as for `solve`). It zeroes with the shot's Coriolis left out, as `solve`'s
`auto_zero` and the CLI's `trajectory --auto-zero` do: the rifle is zeroed once, and the
Earth's rotation belongs to each shot.
`target_height_inches` is an offset from the line of sight, positive up; 0 (the default)
zeroes on the line of sight, as the CLI's `ballistics zero` does.
Returns `zero_angle_radians`, `zero_angle_degrees`, `zero_angle_moa`. Raises on
non-convergence.

### `BallisticsEngine.monte_carlo(hash) => hash`

Bullet keys (optionally nested under `base_inputs`), with the defaults of `solve` (`bc` and
`drag_model` among the required), plus the spreads and the target. It flies
`muzzle_angle_degrees`, or with `"auto_zero" => true` and a muzzle angle of 0 the level-range
zero at `zero_distance_yards` that `solve` flies. The shot's `atmosphere` and `wind` hashes fly
as in `solve`.

| Key | Default | The CLI's `monte-carlo` |
|---|---|---|
| `num_simulations` | 1000 | 1000 |
| `velocity_std_dev_fps` | 0 | 1.0 |
| `angle_std_dev_radians` | 0.001 (0.0573°) | 0.1° (0.001745 rad) |
| `azimuth_std_dev_radians` | 0.001 | half the angle SD (0.05°, 0.000873 rad) |
| `bc_std_dev` | 0.01 | 0.01 |
| `wind_speed_std_dev_mph` | 0 | 1.0 |
| wind direction SD | 0 (no key) | 0 |
| `base_wind_speed_mph`, `base_wind_direction_degrees` | 0, 0. The shot's `wind` hash gives them too; both raises `ArgumentError`. | 0, 0 |
| `target_distance_yards` | none: the trials are compared where the undisturbed shot ends | none, and then no hit probability |
| `hit_radius_inches` | 11.81 (0.3 m) | 0.3 m |
| `muzzle_height_inches`, `ground_threshold_yards` | the bore 1.5 m (59.06 in) above the ground, the ground at 0: a trial ends where it lands | the same |
| air | the `atmosphere` hash, read as in `solve`; with no hash, 59 °F, 1013.25 hPa, 50 %, sea level | 59 °F, 1013.25 hPa, `--humidity` (50), sea level |
| `max_range_yards`, `time_step_seconds`, `wind_segments` | raise `ArgumentError`: every trial flies until it lands or reaches twice the target distance (at least 2000 m), with the engine's 0.001 s step and one base wind | no such flags |
| seed | none: every call draws fresh randomness | none unless `--seed` |

The spreads are this gem's own. To run the CLI's, pass `"velocity_std_dev_fps" => 1.0,
"angle_std_dev_radians" => 0.1 * Math::PI / 180, "azimuth_std_dev_radians" => 0.05 * Math::PI /
180, "bc_std_dev" => 0.01, "wind_speed_std_dev_mph" => 1.0`.

Returns `ranges_yards`, `impact_velocities_fps`, `impact_positions`
(`[{vertical_inches, lateral_inches}, ...]`, each from the undisturbed shot's point at the
target), `hit_probability` (the share of trials within `hit_radius_inches` of that point),
`num_simulations` and `dispersion`: the miss radii of the trials that reached the target plane
about their own mean point of impact, in inches (`nil` with fewer than two arrivals).

```ruby
d = mc["dispersion"]
d["n"]                                        # trials that reached the target plane
d["r50_inches"], d["rayleigh_r50_inches"]     # measured and Rayleigh R50 (CEP); likewise r90, r95, r99
d["mean_radius_inches"], d["rayleigh_sigma_inches"]
d["measured_supported"]                       # {"r50"=>true, "r90"=>false, ...}: fewer than 10 shots
                                              # beyond a measured radius means read its Rayleigh figure
```
### Warnings

Each function warns (`Kernel#warn`, on `$stderr`) once for every key in its hash that it does
not read, and then runs as if the key were not there. The warning names the function and the
key, and the nearest key the function does read when one is within two edits, or the key
another surface's name stands for (`enable_spin_drift` is `use_enhanced_spin_drift`; a
`temperature_f` at the top level belongs inside `atmosphere`):

```
BallisticsEngine.solve ignores key "twist_rate_inchs" (did you mean "twist_rate_inches"?)
BallisticsEngine.solve ignores key "temprature_f" in "atmosphere" (did you mean "temperature_f"?)
BallisticsEngine.solve ignores key :drag_model (keys are strings: did you mean "drag_model"?)
BallisticsEngine.solve ignores key "enable_spin_drift" (did you mean "use_enhanced_spin_drift"?)
BallisticsEngine.solve ignores key "temperature_f" (did you mean "temperature_f" inside "atmosphere"?)
BallisticsEngine.calculate_zero_angle ignores key "max_range_yards"
```

Keys inside `wind`, `atmosphere` and each `bc_segments_data` entry are checked too, and
`monte_carlo` says when a key sits on the wrong side of `base_inputs`. To silence a warning,
drop the key from the hash you pass that function.

## Development

After checking out the repo, run `bundle install` to install dependencies.

To build the native extension:

```bash
bundle exec rake compile
```

To run tests:

```bash
bundle exec rake test
```

## Contributing

Bug reports and pull requests are welcome on GitHub at https://github.com/ajokela/ballistics-engine.

## License

This project is licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
- MIT license ([LICENSE](LICENSE) or http://opensource.org/licenses/MIT)

at your option.
