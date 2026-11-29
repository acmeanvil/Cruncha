# A4 Templates (Reviewer A, ADR-0032 design review)

- Revision: 828c1cc. Machine: the owner's Mac (macOS 26, x86_64, 8 cores, heavily loaded by both reviewers' builds).
- Scope: `templates/` (377 files: 262 calculation templates, 115 table templates), `crates/cruncha-templates` as far as the example runner, `scripts/gen-table-templates.py`.
- Method: the area was worked by a sub-agent of Reviewer A, with the reference library at `/Volumes/data/nate/Engineering Info` mounted. Reviewer A re-ran the TPL-1 script (`python3 -I en_radii.py ../../Cruncha/templates/structural/shapes/en`, from `review/a/work/a4`) and confirms its output. What was run and what was only read is in "Method" and the coverage table below. Each checked template says whether the source itself was opened or the check rests on the reviewer's own knowledge of the formula. No reference text or table is reproduced.
- Counts: 0 critical, 1 high, 2 medium, 2 low.
- Scripts and outputs: `review/a/work/a4/` (`en_radii.py`, `en_radii2.py`, `handcalc.py`, `nosource.py`, `scan.py`, `tbl.py`, `tbl_consistency.py`, `check-all.log`). Target directory used: `review/a/work/target-a4`. No file was added to the copy.

The sub-agent's report follows unchanged.

---

# A4: built-in calculation template library (revision 828c1cc)

Reviewed copy: `review/a/Cruncha`. Scratch folder (scripts and outputs named below): `docs/adr/0032/repro/a/a4`.

## Summary

- 377 templates: 262 calculation templates, 115 table templates.
- The check example ran over all 377: 991 worked examples passed, 0 failed, 0 skipped (the Python environment was present, so Python-cell templates ran), no validation problem.
- Equations of about 150 calculation templates were read line by line against the cited formula (a few by their key result only; see the coverage table). No wrong equation, wrong constant, unit slip or ASD/LRFD mix-up was found.
- 60 key results in 34 templates were recomputed independently (`handcalc.py`); all 60 agree with the templates' expected values within the stated tolerance.
- Table templates: 163 rows in 22 tables were compared with the standard. One defect class was found: the EN section tables' radii of gyration carry one decimal and are cut short (TPL-1).
- Findings: 0 critical, 1 high, 2 medium, 2 low.

## Method

1. Read ADR-0014, ADR-0027, `skills/cruncha-templates/SKILL.md`, `crates/cruncha-templates/src/lib.rs` (`run_tests_with`) and `scripts/gen-table-templates.py`.
2. How an example is compared (`lib.rs:626-645`): each expected value is evaluated as a calc literal, both sides are reduced to SI, the dimensions must be equal and the relative difference must be within `tolerance` (default 1e-9; an expected 0 is compared absolutely). Only scalars can be expected: a vector or text output has no comparison.
3. Units: in `crates/cruncha-units/src/table.rs`, `rpm` is 2π/60 s⁻¹ and `rev` is 2π, while `Hz` is 1 s⁻¹. So `ω = ?? rpm` and `H = T n` are right as written, `f = ω/(2π) = ?? Hz` is right, and a formula that wants revolutions per time needs `N/(1 'rev')` or `n/(2π)`. Every template with an rpm or Hz quantity was checked for this (list under "What held").
4. Equations were compared with the cited work. "Own knowledge" means the standard formula as the reviewer knows it; "source itself" means the page was opened in the mounted library (text search with a small PDFKit tool, `pdfgrep.swift`; no reference text is reproduced here).
5. Hand calculations: `python3 -I handcalc.py` (output in `handcalc.out`). The formulas there were typed from the reviewer's knowledge of the standard or text, not from the template.
6. Tables: selected rows printed with `tbl.py` and compared with the standard's values; every shape and pipe table then checked for internal consistency with `tbl_consistency.py` (r = √(I/A), S = 2I/d, h_o = d − t_f, b_f/2t_f, pipe weight from D and t).
7. All templates: from the copy's root,
   `find templates -name '*.cruncha.md' | sort | xargs <target-a4>/debug/examples/check > check-all.log` (the built example of `cargo run -p cruncha-templates --example check`). Result: `grep -c '· passed' check-all.log` → 991; `grep -c 'FAILED\|skipped\|invalid' check-all.log` → 0.

## Coverage

Verdict "ok" means: every equation agrees with the source formula, constants carry the right units, and the template passes the check example.

### Calculation templates read equation by equation

| Path (under `templates/`) | Checked | Source used | Hand check vs template | Verdict |
| --- | --- | --- | --- | --- |
| `structural/wind/structural.wind.velocityPressure` | Kz power law, 15 ft floor, 0.00256 psf/mph² with units | own knowledge (ASCE 7-10 Eq. 27.3-1, Table 27.3-1) | qz 28.2669 psf vs 28.267 | ok |
| `structural/wind/` gustRigid, topographicFactor, componentsLowRise, mwfrsDirectional, solidSign, structureForce, trussedTower | Eqs. 26.9-6 to 26.9-9, Fig. 26.8-1, zone width a, log interpolation, 16 psf minimum, Fig. 29.5-3 polynomials | own knowledge (ASCE 7-10) | G 0.81127 vs 0.81127; Kzt 1.9256 vs 1.93 | ok |
| `structural/loads/structural.loads.combinations` | all 7 LRFD and 9 ASD combinations and factors | own knowledge (ASCE 7-10 Sec. 2.3.2, 2.4.1) | read only | ok |
| `structural/loads/structural.seismic.baseShear`, `.verticalDistribution` | Eqs. 11.4-1 to 4, Tables 11.6-1/2 limits, Eqs. 12.8-2 to 12.8-7, k | own knowledge (ASCE 7-10) | V 506.235 kN vs 506.24 | ok |
| `structural/loads/structural.snow.roof`, `.stepDrift` | Eq. 7.3-1, Fig. 7-2 corners, pm, rain-on-snow, γ, hd, w | own knowledge; C7 Example 3 numbers found in the source itself (ASCE 7-10 commentary, PDF pp. 483-484) | ps 19.06 psf vs 19.07; hd 3.807 ft vs 3.807; pd 73.10 psf vs 73.1 | ok |
| `structural/connections/` all 7 (basePlates.concentric, boltedPlate.tension, bolts.shearTension, grooveWelds.cjp/.flare/.pjp, welds.filletStrength) | J3-1, J3-3a/b, J3-6a to d, J4-1/2/5, J2-4/5, J2-1, Table J2.5 ϕ and Ω pairs, J8-1/2, Manual Eqs. 14-2 to 14-7, PJP throat geometry with a reinforcing fillet (derived) | own knowledge (AISC 360-22, Manual 15th) | ϕRnv 17.89 kips vs 17.9; fillet 55.685 vs 55.68; bolts 107.354 vs 107.35; block shear 189.469 vs 189.47; ϕPp 788.97 vs 788.97; t_min 1.402 in vs 1.40 | ok |
| `structural/steel/structural.steel.flexureF2` | F2-1 to F2-6, compact limits | own knowledge (AISC 360-22) | Lp 14.13 ft vs 14.1; Lr 66.68 ft vs 66.7; ϕMp 1076 vs 1080 kip·ft | ok |
| `structural/members/` all 16 | ADM buckling constants and E.2/E.3/E.4/F.2/F.3/F.4/G.2; alignment-chart equations; secant and short strut; Cb; general Mcr; F11; plate buckling K; AISC 370 E3/E7/F2/G2 as written | own knowledge for AISC 360, ADM 2015, Shigley, Roark; AISC 370 coefficients not known to the reviewer: equations read for consistency only | F11 Mn 239.187 kip·in vs 239.1869; ADM λt 35.35 vs 35.3 | ok (AISC 370 templates: not independently verified) |
| `structural/beams/` cantileverPointLoad, cantileverUniform, fixedPointLoad, fixedUniform, proppedPointLoad, proppedUniform | reactions, end moments, deflections, position of maximum | own knowledge (Roark Table 8.1, AISC beam diagrams) | R_A 5.18519 kN; y_P 0.987654 mm; M_A −8.88889 kN·m; y_max 0.435374 mm (all equal) | ok |
| `structural/analysis/` frames.portalFixed, frames.portalPinned | Kleinlogel closed forms; drift derived by hand with limits k→0 and k→∞ | own knowledge, derivation | read and derived | ok |
| `mechanical/shafts/` all 13 | Hooke joint ratio and acceleration (derived), press fit Eq. 7-39, spline formulas, keys, pins, Rayleigh/Dunkerley, DE-Goodman/Gerber/ASME/Soderberg, stiffness | own knowledge (Shigley 10th, Machinery's 26th) | d_Goodman 1.6458 in vs 1.65; n_Goodman 1.6258 vs 1.626; n_y 4.501 vs 4.50; p_max 77.625 MPa vs 77.625 | ok |
| `mechanical/springs/` all 14 | Bergsträsser, rate, Table 10-1 ends, buckling, surge frequency in Hz, Zimmerli/Gerber, hooks, Eq. 10-41, DIN 2092 K1 to K4 and stresses, torsion springs, flat and leaf springs, Smalley | own knowledge (Shigley 10th, DIN 2092, Smalley) | k 4.116 lbf/in vs 4.13; F at Ssy 6.446 lbf vs 6.46; f_n 295.375 Hz vs 295.375; k′ 29.19 vs 29.18 lbf·in/turn | ok |
| `mechanical/gears/` bevelGears.geometry, bevelGears.rating, gearGeometry.centreDistance, gearRating.agma, gearRating.juvinall, gearTrains ×3, wormGears.agma | Kv, Ks, Cs, Km, KL/CL, YN/ZN, CH, Cpf, KB, I, Cp; Juvinall Kv curves; Willis; worm Cs, Cm, Cv, f, h_CR, A_min | KL general/critical labels: source itself (Shigley 10th Eq. 15-15, PDF p. 810, and Fig. 14-14, PDF p. 778); rest own knowledge | Wt 164.77 lbf vs 164.8; Kv 1.3771 vs 1.377; σP 6416.9 psi vs 6417; worm Vs 1418.6 vs 1419; e 0.8183 vs 0.818; Wt,all 1456.9 vs 1456 | ok |
| `mechanical/bearings/` 20 of 22 (all but hertzContact.elliptical and .spheres read in part) | PV and wear, Petroff, Sommerfeld, Eq. 12-15/12-22, Trumpler, viscosity fits, L10, Weibull rating, duty cycle, tapered pair, ISO 281 ν1, Archard | own knowledge (Shigley 10th, Juvinall, ISO 281) | L10h 16146 h vs 16150; C_req 6749.0 lbf vs 6749; f 0.01579 vs 0.0158; H 248.05 W vs 248; Hertz p_max 353.1 MPa vs 352 | ok |
| `mechanical/pressure/` heads ×3, vessels ×5, rectangularPlates ×2 | UG-32 and Appendix 1-3/1-4, K, M, limits; Lamé cylinder and sphere; Roark cone; Navier series | own knowledge (ASME VIII-1, Roark) | t 0.4488 in vs 0.45; hoop 26 MPa vs 26 | ok |
| `mechanical/fastening/` boltTorque.simple, boltedJoint.fatigue, .nasaMargins, .tension, rivetedJoints.shear, threads.strength | VDI 2230 Eq. 127, Shigley Eqs. 8-17 to 8-38, frusta, NASA-STD-5020 margins and interaction exponents, thread shear areas | own knowledge | M_A 107.8 N·m vs 108; kb 5205 vs 5210 kip/in; km 8953 vs 8950; nL 2.177 vs 2.18 | ok |
| `mechanical/fastening/` powerScrews.torque, weldCapacity.fillet | key result only | own knowledge (Shigley Ex. 8-1) | T_R 26.177 N·m vs 26.18; T_L 9.774 vs 9.77; F_all 22.2739 kips vs 22.2739 | ok |
| `mechanical/stress/` fatigue.enduranceLimit, .life, .notchFactor, .fluctuating, fracture.criticalCrack | Marin factors with unit-bearing constants, f, a, b, Miner, Neuber constant in kpsi and inches, K_I | own knowledge (Shigley 10th) | n_Goodman 3.021 vs 3.02 | ok |
| `mechanical/columns/mechanical.columns.eulerJohnson` | tangent slenderness, Euler/Johnson | own knowledge (Shigley Ex. 4-17) | λ1 90.40 vs 90.4; Pcr 87.95 kN vs 88 | ok |
| `mechanical/brakes/` flywheels.energyFluctuation, .punchPress | Eq. 16-64, rotating disk stresses (derived from Eq. 3-55) | own knowledge | read only | ok |
| `mechanical/drives/` flatBelts.capacity, flatBelts.design; rollerChains.drive and wormGears read for rpm handling | belting equation, Fc = (w/g)V², V = n d/2 | own knowledge | read only | ok |
| `mechanical/vibrations/dynamics.balancing.iso1940` | e_per = G/Ω with n in rpm | own knowledge | read only | ok |
| `mechanical/mechanics/` impactLoading.torsion, capstan ×2, gyroscope.roll | energy method, e^{fφ}, gyroscopic couple | own knowledge | read only | ok |
| `mechanical/strain/mechanical.strainRosettes.rectangular` | Mohr circle, atan2 argument order (x, y in this language) | own knowledge | read only | ok |
| `mechanical/seals/mechanical.lipSeals.speed` | v = π d N/(1 'rev') | own knowledge | read only | ok |
| `fluids/` all 9 | hydrostatics, centre of pressure, drag, Strouhal in Hz, Stokes, Darcy-Weisbach, Colebrook | own knowledge | read only | ok |
| `hvac/psychrometrics/hvac.psychrometrics.moistAir` | Hyland-Wexler coefficients, W, h, v, dew point coefficients | own knowledge (ASHRAE Fundamentals Ch. 1) | read only | ok |
| `chemistry/combustion/chemistry.combustion.stoichiometricAir` | stoichiometry | own knowledge | read only | ok (TPL-5) |
| `geometry/sections/geometry.sections.iSection` | A, I, S, Z, J, Cw, rts | own knowledge | read only | ok |
| `physics/kinematics/` both; `measurement/uncertainty/` | kinematics; GUM first-order propagation | own knowledge | read only | ok |

### Table templates spot-checked (163 rows, 22 tables)

| Table | Rows checked | Source used | Verdict |
| --- | --- | --- | --- |
| `structural.tables.aisc.w` | W44X335, W36X150, W24X68, W21X44, W18X50, W14X90, W14X22, W12X26, W10X49, W8X31, W6X15: A, d, bf, tw, tf, Ix, Zx, Sx, rx, Iy, Zy, Sy, ry, J, Cw | own knowledge (AISC Manual Table 1-1) | ok |
| `structural.tables.aisc.hss` | HSS12X8X1/2, HSS8X4X1/4, HSS6X6X3/8, HSS4X4X1/4 | own knowledge (Manual Table 1-11/1-12; design wall 0.93 t) | ok |
| `structural.tables.aisc.l` | L6X4X3/8, L4X4X1/2, L3X3X1/4 (d is the shorter leg, as the AISC database defines it; the column says so) | own knowledge (Manual Table 1-7) | ok |
| `structural.tables.aisc.c` | C15X50, C12X20.7, C8X11.5 | own knowledge (Manual Table 1-5) | ok |
| `mechanical.tables.pipe.steel` | NPS 2 (40, 80, 160, XXS), NPS 2 1/2 (40, 80, 160, XXS), NPS 4 (40): OD, wall, lb/ft | own knowledge (ASME B36.10M) | ok |
| `mechanical.tables.asme.hexCapScrew` | 1/4, 1/2, 3/4, 1: threads, body, F, G, H | own knowledge (ASME B18.2.1, B1.1) | ok |
| `mechanical.tables.asme.socketHeadCapScrew` | #10, 1/4, 1/2 | own knowledge (ASME B18.3) | ok |
| `mechanical.tables.iso.socketHeadCapScrew` | M6, M8, M12 | own knowledge (ISO 4762) | ok |
| `mechanical.tables.iso.hexNut` | M8, M10, M16 | own knowledge (ISO 4032) | ok |
| `mechanical.tables.asme.hexNut` | 1/2, 3/4 | own knowledge (ASME B18.2.2) | ok |
| `mechanical.tables.boltGrades.iso898` | all 7 classes: Sp, Sy, Sut | own knowledge (Shigley 10th Table 8-11) | ok |
| `mechanical.tables.boltGrades.astmStructural` | A307, A325 ×2, A354 BC/BD, A449 ×3, A490 | own knowledge (Shigley 10th Table 8-10) | ok |
| `structural.tables.asce7.importance`, `.periodCu`, `.periodParameters`, `.seismicSystems`, `.siteFa`, `.siteFv`, `.snowExposure` | every row (4, 5, 4, 19, 25, 25, 13) | own knowledge (ASCE 7-10 Tables 1.5-2, 12.8-1, 12.8-2, 12.2-1, 11.4-1, 11.4-2, 7-2) | ok |
| `structural.tables.adm.table5` | C 2 × 1.22, C 3 × 1.73, C 6 × 3.63: all 16 columns | source itself (Aluminum Design Manual 2015, Part V Table 5, PDF p. 244) | values ok; symbols differ (TPL-4) |
| `structural.tables.en.ipe`, `.heB` | IPE 200, IPE 300, HE 200 B, HE 300 B | own knowledge (earlier ArcelorMittal catalogue); the cited V2026-1 programme is not in the library | I, W, A ok; i_y, i_z cut (TPL-1) |

Generator units (`scripts/gen-table-templates.py`): AISC weight is labelled `lbf/ft` and the nominal weight agrees with 3.4 A for W, S, HP, C, MC, L (A based on 0.93 t for HSS and pipe explains their 7 %); EN mass `kg/m` agrees with 0.785 A; EN `I_w` is multiplied by 1000 into cm⁶ and says so; pipe `lb/ft` agrees with 10.69 (D − t) t within 1.2 % for 233 of 237 rows (the four others are the standard's own two-digit rounding at NPS 1/8 and 1/4). No in/mm, in³/in⁴ or ×10³ slip found.

## Findings

### TPL-1 (high) EN section tables give radii of gyration cut to one decimal: up to 5.4 % low for I and H sections, up to 3.9 % high for channels

- Where: `templates/structural/shapes/en/structural.tables.en.*.cruncha.md`, columns `i_y` and `i_z` (for example `structural.tables.en.ipe.cruncha.md:140-142` and `:170-172` for the columns, `:51` IPE 80, `:45` IPE 200; `structural.tables.en.upn.cruncha.md:45` UPN 65; `structural.tables.en.ub.cruncha.md:238`). Passed through unchanged by `scripts/gen-table-templates.py:373-409`.
- What: in the 15 I and H families (IPE, IPE A/AA/O/V, HE A/AA/B/M/X, HD, HL, HP, UB, UC; 1,186 values) the tabulated radius has one decimal in cm and is never more than 0.1 % above √(I/A) of the same row, while it falls short by up to 0.5 % to 5.4 % depending on the family; where rounding and cutting differ, the value is the cut one. A printed table rounds, it does not cut, so digits were lost on the way from the catalogue to the dump. In the channel families (UPN, IPN, UPE, PFC) the one-decimal value is rounded, so it errs both ways. Angles carry two decimals and agree. The same rows give I, W and A to four figures. ADR-0027 says values are stored as the table prints them (`docs/adr/0027-*.md:49`). Earlier ArcelorMittal catalogues to the same EN standard print these radii to three figures (IPE 200: 8.26 and 2.24 cm; HE 200 B: 8.54 and 5.07 cm; own knowledge). The cited V2026-1 programme is not in the reference library, so which digits it prints was not checked.
- Failure: a user inserts IPE 80 and gets `i_z = 1 cm`; √(I_z/A) from the same row is 1.057 cm, so slenderness L/i_z is 5.7 % high and the Euler load 10.5 % low. IPE 200: `i_z = 2.2 cm` against 2.234 (catalogue 2.24). HE 300 B: `i_y = 12.9 cm` against 12.99. UB 152 x 89 x 16: 2 cm against 2.103. On the unsafe side, UPN 65: `i_z = 1.3 cm` against 1.252, slenderness 3.7 % low, Euler load 7.9 % high; IPN 160: 1.6 against 1.549.
- Confidence: reproduced for the inconsistency (`python3 -I en_radii.py ../../Cruncha/templates/structural/shapes/en` from the scratch folder prints "rows compared 1405 … cut to 1 decimal where rounding would go up: 593 … largest shortfall: (-0.0538…, ('IPE 80', 'i_z', 1, 1.057))"; per family: `python3 -I en_radii2.py …`, saved in `en_radii2.out`). Read only for what the catalogue prints.
- Fix: re-extract `iy`, `iz` (and check `ss`, which also carries two figures) from the catalogue with all printed digits in Lacewing's shape data, regenerate, and bump the table versions. If the catalogue really prints one decimal, compute the radii as √(I/A) in the template's own cells instead and drop the columns.
- Test: add to `crates/cruncha-templates/tests/library.rs` a check over every shape table that has `A`, an `I` and its radius: |i − √(I/A)| ≤ 0.5 % of i. It fails now on 674 of the 1,405 EN radius values and passes after the fix (AISC tables pass today except three pipe rows whose values are AISC's own; give those an allowance by name).

### TPL-2 (medium) 33 templates have only worked examples computed by hand from the template's own formula

- Where: listed by `python3 -I nosource.py ../../Cruncha/templates` (47 templates whose examples name no published example, problem, table or figure; 33 of them after removing those that quote a number "after" a named book). Examples: `templates/structural/analysis/structural.frames.portalFixed.cruncha.md`, `…/structural.frames.portalPinned.cruncha.md`, `templates/structural/loads/structural.loads.combinations.cruncha.md`, `templates/structural/members/structural.ltb.rectBarF11.cruncha.md`, `templates/mechanical/springs/mechanical.waveSprings.smalley.cruncha.md`, `…/mechanical.conicalSprings.uniformPitch.cruncha.md`, `templates/mechanical/pressure/mechanical.pressureHeads.hemispherical.cruncha.md`, `…/mechanical.pressureVessels.thinCone.cruncha.md`, `templates/mechanical/vibrations/dynamics.balancing.iso1940.cruncha.md`, `…/dynamics.criticalSpeeds.shaft.cruncha.md`, `templates/mechanical/seals/mechanical.lipSeals.speed.cruncha.md`.
- What: `skills/cruncha-templates/SKILL.md` ("A converted or published template carries at least one case from a cited source, as well as hand checks") and ADR-0014 (`docs/adr/0014-*.md:139`) ask for a cited case. In these templates every expected value is the same formula worked by hand (or by Lacewing's test of the same formula), so a formula transcribed wrongly from the standard would still pass.
- Failure: none found. The reviewer checked 14 of the 33 against the standard formula independently (portal frames, combinations, F11, wave and conical springs, hemispherical head, thin cone, ISO 1940, lip seal, combustion, floating box, depth, torsion bar) and all are right. The other 19 rest on the template's own arithmetic.
- Confidence: reproduced (the script; output in `nosource.out`).
- Fix: add one case from a published example or a tabulated value to each (for instance AISC Manual Table 3-23 or Kleinlogel for the portal frames, an ASCE 7 commentary combination example, a Smalley catalogue part for the wave spring), or mark the template's `source` so the library view shows "hand check only".
- Test: a library test that fails when no `tests.source` of a non-table template names a work other than "By hand" or "Lacewing Lab".

### TPL-3 (medium) Promised outputs with no expected value in any worked example

- Where: `python3 -I scan.py ../../Cruncha/templates | grep UNTESTED` lists 13 templates where half or more of the declared `outputs` appear in no `expect`: `mechanical.gearGeometry.centreDistance` (most of its outputs), `mechanical.stiffenedPlates.frame` (15 of 30), `mechanical.gearRating.agma` (16 of 33, among them `K_(B,P)`, `Y_(N,G)`, `Z_(N,G)`, `V_max`), `mechanical.toothThickness.chordal`, `.overPins`, `.span` (8 of 12 or 13 each), `mechanical.rivetedJoints.shear` (8 of 17), `structural.catenary.lengthGiven` (6 of 13), `dynamics.torsional.holzer` (4 of 8), `mechanical.curvedBeams.rectangle` (5 of 11), `mechanical.shaftCriticalSpeed.influence` (3 of 7), `structural.seismic.verticalDistribution` (3 of 7), `mechanical.lubricantViscosity.roelands` (1 of 3). Also `structural.catenary.lengthGiven.cruncha.md:36-41`: the case's only `expect` is the input `l`, which cannot fail (its `checks = "fail"` is the real assertion).
- What: an output the manifest promises is not compared in any case, so an error in its formula is not caught by the library test. For `structural.seismic.verticalDistribution` the cause is the runner: `F_x`, `C_vx`, `V_x` are vectors and `crates/cruncha-templates/src/lib.rs:513-527` compares scalars only; the template works round it with scalar aliases (`F_(x,top)`, `V_(x,base)`).
- Failure: none found in the ones read (gearRating.agma's untested K_B, Y_N and Z_N branches agree with Shigley 10th Eq. 14-40 and Figs. 14-14 and 14-15; rivetedJoints' untested values are intermediate allowables). The risk is a later edit that breaks a branch without a failing test.
- Confidence: reproduced (the script; output in `scan.out`).
- Fix: add the missing outputs to an existing case's `expect`; let `expect` take a vector literal (`"[1; 2; 3] kN"`) in `run_tests_with`.
- Test: a library test that every name in `outputs` appears in at least one case's `expect` (scalar or vector), with a short allow-list for text outputs such as `SDC`.

### TPL-4 (low) ADM Table 5: the template's `t_f` is the manual's `t`, and the manual's `tf` is the template's `t_1`

- Where: `templates/structural/shapes/aluminum/structural.tables.adm.table5.cruncha.md:82-98` (columns), `:31` (C 6 × 3.63).
- What: the Aluminum Design Manual 2015, Part V Table 5 (PDF p. 244) heads the 0.343 in column "average flange thickness, t" and the 0.200 in column "flange tip thickness, tf". The template stores 0.343 under symbol `tf` / var `t_f` ("Flange thickness") and 0.200 under `t1` / `t_1` ("Flange tip thickness"). The numbers are right; the symbol `tf` means something else in the cited table.
- Failure: an engineer who checks `t_f = 0.343 in` for C 6 × 3.63 against the manual's `tf` column reads 0.200 in and takes the table for wrong, or takes 0.200 in from the manual where the calculation wants the average thickness.
- Confidence: read only (source page opened; rows C 2 × 1.22, C 3 × 1.73 and C 6 × 3.63 compared in all 16 columns, all equal, including the manual's own r_y = 0.50 and 0.41 that differ from √(I_y/A)).
- Fix: name the column "Average flange thickness (ADM t)" and the other "Flange tip thickness (ADM tf)"; check Tables 4 and 6 for the same naming.
- Test: a snapshot of the column names of `structural.tables.adm.table5` in the generator's test.

### TPL-5 (low) Molar mass of dry air: the calc uses 28.965 g/mol, the reference line says 28.966

- Where: `templates/chemistry/combustion/chemistry.combustion.stoichiometricAir.cruncha.md:26` (locator, 28.966) and `:97` (`M_air = 28.965 g/mol`).
- What: the template cites the handbook's value 28.966 and computes with 28.965.
- Failure: the stoichiometric air-fuel ratio of methane is 17.2385 with 28.965 and 17.2391 with 28.966: 0.003 %, no effect on a result, but the file contradicts itself.
- Confidence: read only.
- Fix: use 28.966 and regenerate the expected values, or correct the locator.
- Test: the existing methane case with `AFR_s` at four decimals.

## What held

- rpm, rev and Hz: every use read was right. `N/(1 'rev')` before V = πDn (boundary bearings, lip seals, journal bearings); `n/(2π)` for revolutions (rolling bearing life, duty cycle, tapered pair, lubrication n·dm); `n/(1 'rpm')` where an empirical formula wants the number (involute spline Eq. 7, roller chain, worm h_CR); `V = n d/2`, `H = T n`, `W_t = H/(n d/2)` with n as an angular rate (gears, belts, bevel forces, punch press); `ω = ?? rpm` for critical speeds; `f = ω/(2π) = ?? Hz` in the vibration templates; the spring surge frequency `½√(k/m) = ?? Hz` (hand value 295.375 Hz equals the template's); `e_per = G/n` in ISO 1940.
- Unit-specific empirical formulas strip and attach units correctly: 0.00256 'psf/mph^2', Ta = Ct (hn/ft)^x s, γ = 0.13 pg/psf + 14, hd in ft, Marin ka with Sut/MPa, kb with d/7.62 mm, Neuber √a with Sut/ksi and a in inches, Sut = A/(d/d_A)^m, Eq. 10-41 in psi, worm Cs/Cv with inches and ft/min, AGMA Kv with V in ft/min, Ks with F and 1/P in inches, Seireg-Dandage viscosity in °F, Saybolt, Walther in kelvins, ASHRAE saturation pressure in kelvins and Pa, ISO 281 ν1 with r/min and mm.
- ASD and LRFD pairs: every ϕ and Ω pair read in the AISC templates is the specification's (0.75/2.00 bolts, fillet and PJP shear, rupture, block shear; 0.90/1.67 yielding, flexure, compression; 1.00/1.50 shear yielding; 0.80/1.88 PJP tension and compression; 0.65/2.31 bearing on concrete), and required strengths are described as factored or service accordingly.
- Piecewise limits: F2 Lp/Lr, F11 0.08E/Fy and 1.9E/Fy, ADM λ1/λ2 limits, SDC table limits, snow slope corners and the 15° and W/50 conditions, hemispherical head 0.665 SE and 0.356 L, AGMA Cpf and KL/YN/ZN ranges, worm Cs/Cm/Cv ranges, friction ranges, Johnson/Euler tangent point.
- Shigley's bevel stress-cycle factor labels (1.683 N^−0.0323 critical, 1.3558 N^−0.0178 general) are as the 10th edition prints them (PDF p. 810); the reviewer first suspected them swapped and the source settled it.
- AISC, ASME, ISO, ASCE 7 and ADM table rows sampled agree with the standards; the angle table's d (shorter leg) and b (longer leg) follow the AISC database's definitions and are labelled.

## Not reached

- Equations not read: `mechanical/fits` (3), `mechanical/gdt` (12), `mechanical/strain` except the rectangular rosette (4), `mechanical/seals` O-ring and quad-ring glands (3), `mechanical/brakes` except the two flywheels (13), `mechanical/drives` timing belts, V-belts, metal belts, wire rope and most of roller chains (5), `mechanical/vibrations` except ISO 1940 (12), `mechanical/mechanics` impact and gyroscope.turning (6), `mechanical/stress` curved beams, fracture (3 others), reliability, residual stresses, static failure, stress concentration (17), `mechanical/fastening` adhesive joints, bolt groups, intermittent welds, power screw stresses, thread basic size, VDI 2230 (2), weld fatigue and weld groups (12), `mechanical/gears` external geometry and the three tooth-thickness templates (4), `mechanical/bearings` Hertz elliptical and spheres beyond the key result, `mechanical/pressure` stiffened plates (3), `structural/analysis` catenary, sections and tensile (9), `structural/beams` simplePointLoad, simpleTriangular, simpleUniformDiagrams, twoSpanUniform (4), `geometry` rectangular tube, `materials` (1). All of them pass the check example.
- AISC 370 (stainless) coefficients and Design Guide 27 examples were not opened; the four stainless templates were read for internal consistency only.
- Python cells (beam diagrams, clamped-string frequency, Colebrook) were read but their numerical output was checked only through the check example.
- Table templates not sampled: washers (14), EN 16983 disc springs (3), SFIA cold-formed (5; internal r = √(I/A) check only), ADM tables other than Table 5, EN families other than IPE and HE B beyond the radius check, stainless and large pipe, the other screw and nut tables, SAE and F593 grades.
- The ArcelorMittal V2026-1 programme (source of the EN tables) and Lacewing's JSON dump are not in the copy or the reference library, so TPL-1's cause was not traced past the generator.
- ASCE 7-10 Fig. 7-9's lower bound on the drift fetch (the template uses 20 ft) is in a figure the text search could not read; it was not confirmed against the source.
