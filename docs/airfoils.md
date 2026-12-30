<!-- SPDX-License-Identifier: MIT -->
# Airfoil sections

The shared model of an airfoil (mitcad#6183): one definition, one evaluator
and one set of rules for every tool that has an airfoil, the sketch's
airfoil, the wing's root and tip and the propeller's stations. It is for
those who write such a tool or add a family of profiles. The wing's own
document is
[solid-features.md](../core/model-api/src/reference/solid-features.md#wing-a-solid-panel-from-two-airfoils),
and the propeller's (mitcad#7254) is
[there too](../core/model-api/src/reference/solid-features.md#propeller-a-hub-and-equal-blades).

The sketch's Airfoil (mitcad#6184) uses it:
`core/sketch/src/sketch_airfoil.rs` keeps `AirfoilDef` in the sketch and
draws `AirfoilSection` as its curves before every solve
([commands and
queries](../core/model-api/src/reference/sketch-geometry.md#airfoils-in-a-sketch),
[panel](../app/COMMANDS.md#airfoils-in-sketches)). The `airfoil_profile`
query and the panel rows `app/commands/AirfoilInputs.hpp` are for every
tool with a profile.

The code is `core/sketch/src/airfoil/` (`mitcad_sketch::airfoil`), pure
geometry and parameters: no kernel, no sketch entities. Percentages are in
`core/model-base/src/ratio.rs`. Insert Points' airfoil files (mitcad#2232,
`mitcad_sketch::point_file`) are separate: they are drawn once and keep no
definition.

| File | What it has |
|---|---|
| `definition.rs` | `AirfoilDef`, `AirfoilProfile`, `TrailingEdge`, `Placement`; `AirfoilDef::resolve` |
| `four_digit.rs` | the NACA four-digit values, codes, formulas and ranges |
| `preset.rs` | `apply_preset`: a designation set into inputs |
| `surfaces.rs` | the traits a profile implements, normal offsets, trailing edges |
| `section.rs` | the curves: `UnitSection` (chord 1), `AirfoilSection` (placed) |
| `family.rs`, `designation.rs` | the list of NACA families, and which one a written code names |
| `five_digit.rs`, `four_digit_modified.rs`, `six_series.rs`, `six_a_series.rs`, `conformal.rs` | [the other NACA families](#the-five-digit-modified-four-digit-6-series-and-6a-series-families) |
| `file_section.rs`, `file_fit.rs` | [sections from a file](#sections-from-a-file) |

## The definition

`AirfoilDef<P>` is generic over how a value refers to its parameter, as
every feature's definition is: `ParamId` in the model, the parameter's name
in design files, `ValueInput` in commands, `f64` with the values.

| Slot | Unit | Meaning |
|---|---|---|
| `profile.camber_ratio` | unitless | greatest height of the mean line over the chord |
| `profile.camber_position_ratio` | unitless | where that is, from the leading edge |
| `profile.thickness_ratio` | unitless | greatest thickness |
| `trailing_edge.thickness` | length | only of a custom trailing edge |
| `placement.chord` | length | the chord |
| `placement.incidence_angle` | angle | positive raises the leading edge |
| `placement.pivot_ratio` | unitless | the point of the chord that stays: 0 the leading edge, 0.25 the quarter chord, 1 the trailing edge |
| `placement.x`, `placement.y` | length | where the pivot lies |

The three profile slots are those of `naca_four_digit`; another kind of
profile has its own. In a file:

```json
{
  "profile": {"type": "naca_four_digit", "camber_ratio": "d1",
              "camber_position_ratio": "d2", "thickness_ratio": "Thick"},
  "trailing_edge": {"type": "custom", "thickness": "d3"},
  "placement": {"chord": "Chord", "incidence_angle": "d4",
                "pivot_ratio": "d5", "x": "d6", "y": "d7"}
}
```

`trailing_edge` is left out when it is `standard`. A wing puts
`AirfoilProfile` and `TrailingEdge` into a definition of its own, one for
the root and one for the tip, with the chords and the twist beside them.

## Values are parameters

- **Each number is an ordinary model parameter.** `AirfoilDef::resolve`
  makes a literal a parameter of the feature with an automatic name (`d1`),
  as every feature's value; it can be renamed, driven by an expression and
  used in one anywhere else (`Chord * Thick` is a length). `resolve`'s
  `prefix` puts the slots under the feature's own path
  (`airfoils[a1].profile.thickness_ratio`).
- **An edit keeps the parameters.** With the stored definition as `old`,
  each slot keeps its parameter, so its name and what uses it stay.
- **All or nothing.** An input that is refused (a wrong unit, an unknown
  name, a circular reference) or a section that is not valid leaves the
  parameters as they were.
- **The unit follows from the slot's name** (`slot_unit`): `_ratio`,
  `_coefficient` and `_index` are unitless, `angle` is an angle, anything
  else a length.

### Percentages

The parameter of a `_ratio` slot holds the fraction: 12 % is `0.12`. In the
expression language `%` is the remainder, so a percentage is read before the
expression, in `_ratio` slots only:

| Entered | Read as |
|---|---|
| `12 %`, `12%`, `12,5 %` | 0.12, 0.125 |
| `Thick = 12 %` | a parameter `Thick` with 0.12 |
| `0.12` | 0.12, which is 12 % |
| `12` | 12, which is 1200 %: refused by the range, which says how to write it |
| `Thick / 2`, `17 % 5` | the expression, `%` its remainder |
| `Thick %` | refused, with how to write it |

A bare number is never taken for a percentage: the same text means the same
in a panel, a command and the parameters table. `ratio_text` gives what a
field shows: a plain number as the percentage that reads back as exactly it,
a formula as it is.

## Designations are presets

`AirfoilProfile::from_designation` reads `2412`, `0012` or `NACA 2412`;
leading zeros count. The designation is not stored:
`AirfoilProfile::designation` gives it back from the values when they are
exactly a code's, and None for a custom profile, so that nothing is called
by a name that is not its own.

`apply_preset` sets a designation into a profile's inputs:

- A literal, in the profile's own parameter or typed in a panel, takes the
  preset's value; the parameter and its name stay.
- A formula stays: an expression, a reference to a parameter of another
  owner, or a parameter two inputs share. One that gives another value than
  the preset is reported (`KeptFormula`: field, formula, its value, the
  preset's), and the profile is custom until it is changed.
- `Formulas::Replace` puts the preset's numbers in place of the formulas,
  for a user who asked for it.

## Trailing edges

| `type` | Section |
|---|---|
| `standard` | as the definition gives it: a four-digit profile's is 0.0021 · 5 t on each side (2.52 mm per meter of chord for 12 %), closed by a segment |
| `sharp` | the curves meet in a point, no segment |
| `custom` | `thickness` whatever the chord is, square to the mean line, closed by a segment |

Another edge than the definition's changes half the thickness by the
difference at the trailing edge times `x⁴`. For the four-digit profile that
is the usual change of the last coefficient (0.1036 for 0.1015 is sharp).

## The curves

`AirfoilSection::new` gives the placed section in millimetres: `upper` and
`lower`, both from the leading edge to the trailing edge, `trailing_edge`
(None when sharp), and the leading edge, the chord's end, the pivot and the
quarter chord as points. `outline` is the closed loop, `segments` the same
for the kernel.

- **Exact surfaces.** The thickness is laid off square to the mean line,
  with the analytic slope. Without camber the mean line is the chord, with
  no division by the camber's place. Everything is a function of the station
  `s = √x`, in which the nose is smooth.
- **Tolerance.** The curves are clamped cubic splines through exact points
  with the exact derivatives at both ends. Every sampled point of the exact
  surfaces is within `FIT_TOLERANCE`, 0.000 002 of the chord (0.0006 mm on
  300 mm); `deviation` is the largest distance found. A span that is too far
  is halved; a profile that needs more than `MAX_CONTROL` (120) control
  points is refused, not drawn less exactly.
- **Nose.** The two curves start at one point with opposite derivatives, so
  they have a common tangent there.
- **Greatest camber.** The mean line's curvature jumps where its two
  parabolas meet, so the definition itself has a corner there of a few
  hundredths of a degree. The curves are smooth and round it within the
  tolerance.
- **Matching.** Both curves are on the same knots, and
  `UnitSection::matched` puts several profiles (a root and a tip) on the
  same knots too: a loft joins equal parameters and needs no other matching.
  `UnitSection::between` is the section part of the way.
- **Identity.** The edges are `upper`, `lower` and `trailing_edge`
  (`AirfoilEdge`) whatever the values are. The number of control points
  follows from the shape, not from the chord or the place. Changing between
  a sharp and another trailing edge adds or removes `trailing_edge` only.

## What is refused

Each message says in words what is wrong and what to do; it has no names,
ids or coordinates.

| What | Allowed |
|---|---|
| a four-digit code | four digits, the thickness not 00, the first two digits both zero or neither |
| thickness | from 0.1 % to less than 100 % |
| camber | 0 % to 50 % |
| camber position, with camber | 1 % to 99 %; without camber any number |
| chord | greater than zero |
| custom trailing edge | 0.0001 mm or more, and thinner than the section |
| standard trailing edge | 0.0001 mm or more on this chord |
| incidence, pivot, x, y | finite numbers |
| the section | does not fold or cross itself |

A section folds where half its thickness reaches the mean line's radius of
curvature; crossing is looked for in the curves' polyline.

## The five-digit, modified four-digit, 6-series and 6A-series families

Four more families of NACA profiles (mitcad#6187), each in a file of its own:

| `type` | File | Designations | Slots after `profile.` |
|---|---|---|---|
| `naca_five_digit` | `five_digit.rs` | `23012`, reflexed `23112` | `design_lift_coefficient`, `camber_position_ratio`, `thickness_ratio` |
| `naca_four_digit_modified` | `four_digit_modified.rs` | `0012-63`, `2409-34` | the three of `naca_four_digit`, `leading_edge_index`, `thickness_position_ratio` |
| `naca_six_series` | `six_series.rs` | `63-212`, `65-415 a=0.5` | `design_lift_coefficient`, `uniform_load_ratio`, `thickness_ratio` |
| `naca_six_a_series` | `six_a_series.rs` | `63A010`, `63A409` | `design_lift_coefficient`, `thickness_ratio` |

Beside the slots, which are parameters, three choices are part of the
definition: `reflexed` of a five-digit profile (true or false, left out when
false) and `series` of the last two (`"63"` to `"66"`, `"63A"` to `"65A"`).
Slots with one name mean the same in every family.

```json
{"type": "naca_five_digit", "design_lift_coefficient": "d1",
 "camber_position_ratio": "d2", "reflexed": true, "thickness_ratio": "Thick"}
{"type": "naca_six_series", "series": "63", "design_lift_coefficient": "d1",
 "uniform_load_ratio": "d2", "thickness_ratio": "Thick"}
```

`AirfoilFamily` lists the families of codes with the names a person reads and
the profile each starts with, for a tool's list.

### What a designation means

`designation.rs` reads a designation by its form; spaces, small letters and a
dash for the hyphen do not matter, and leading zeros count.

| Form | Values |
|---|---|
| `LPQTT` | design lift 0.15 · L; camber position 5 % · P, P from 1 to 5; Q 0 simple or 1 reflexed (P from 2); thickness TT % |
| `MPTT-IX` | the four-digit MPTT; leading edge index I, 1 to 8; greatest thickness at 10 % · X, X from 2 to 6 |
| `6S-LTT` | series 63 to 66; design lift L / 10; thickness TT %; `a=` after it, 1 without it |
| `6SALTT` | series 63A to 65A; design lift L / 10; thickness TT % |

The digit after a 6-series family, the range of lift with low drag (`63₁-212`,
`631-212`, `63_1-212`, `64₁A212`), is read and left out: it says nothing about
the shape. Refused, each with its reason in words:

- `65,3-218` and `65(216)-415`, whose thickness is that of another section
  scaled, and fractions such as `64A005.92`;
- the family 67, of which Report 824 has a single section, 66A, and the
  1-series and the 7-series, which are other families;
- a modified five-digit code (`23012-64`);
- `0012-03`, a sharp leading edge, which has no common tangent, and
  `0012-93`: the index 9 stands for "three times the radius or more", not for
  9 on the scale of the others.

### The shapes

- **Five-digit.** The four-digit thickness. The mean line is NACA Report 537's,
  with the report's table for the five places of the codes. Between them its
  `r` is the polynomial through the table, and its factor follows from the
  design lift by thin airfoil theory, so the places between are continuous and
  the codes are exactly the table. The curvature is continuous.
- **Modified four-digit.** NACA Report 492's two polynomials, which meet at the
  greatest thickness with one curvature. An index of 6 is the four-digit
  leading edge; the radius goes with its square. The one number the report
  tabulates by the thickness position is the polynomial through its table
  between them. `0012-63` is near the 0012 and not the same section. The
  trailing edge is 0.02 · t thick.
- **6-series.** The thickness is a conformal mapping (`conformal.rs`): one pair
  of functions for a family, and one factor of them for a thickness, found so
  that the section is exactly as thick as entered. A 21 % section is thus not
  a 6 % one stretched: at 0.5 % of the chord it is 3.1 times as thick, not 3.5
  times. The trailing edge is sharp. The mean line has an even load to `a`.
- **6A-series.** Its own mapping to 80 % of the chord, straight from there to a
  trailing edge 0.0042 · t thick (0.126 mm for 10 % on a chord of 300 mm; a
  wing takes it unless the panel is more than about 2000 · t chords long), and
  the mean line a = 0.8 (modified) of NACA
  Report 903. A cubic joins the report's two parts of it between 85 % and
  90 %, where they are 0.06 % of the chord apart for a lift coefficient of 1;
  what the report tabulates is kept.

**Leading edge of the 6-series and 6A-series.** The formula's mean line has an
infinite slope there. As in the published sections the thickness is laid off
square to the slope at 0.5 % of the chord, held to the leading edge; over the
0.25 % in front of that place the direction goes over smoothly, because holding
it at once leaves a corner of one to two degrees. A family says this in
`ThicknessOnMeanLine::direction`, which is the mean line's slope for the
others. With a = 1 the slope is infinite at the trailing edge too, and the last
0.5 % of the mean line is a parabola.

### Ranges

| What | Allowed |
|---|---|
| thickness of a five-digit or modified four-digit profile | from 0.1 % to less than 100 % |
| thickness of a 6-series or 6A-series profile | 1 % to 30 % (the published sections are 6 % to 21 %) |
| design lift coefficient | 0 to 2; 0 is symmetric |
| camber position, five-digit | 5 % to 25 %, reflexed 10 % to 25 % |
| leading edge index | 0.1 to 10 |
| position of the greatest thickness | 20 % to 60 % |
| `uniform_load_ratio`, with lift | 0 % to 99 %, or exactly 100 % |

### Changing the family

`apply_preset` with a designation of another family, and `change_family`
without one, match the inputs by their fields:

- A field both families have keeps its parameter and its formula. A formula
  that gives another value than the preset is in `kept`, as within a family.
- A formula of a field the new family does not have cannot stay. It is in
  `dropped` (`DroppedFormula`), for the tool to say before the edit is
  submitted: a formula in a parameter of the profile's own, which goes with
  the field, by its expression. A plain number is dropped without a word.
  `dropped_formulas` gives the same between any two profiles, also when a
  file takes the place of a family, and `formulas_of` names all of a
  profile's, before the file is chosen.
- `Formulas::Replace` replaces what has a field: with the preset's numbers, or
  in `change_family` with the number each formula gives now. `dropped` has the
  others all the same.
- `change_family` keeps numbers too. One the new family cannot have, such as a
  camber position of 40 % in a five-digit profile, takes the value of the
  family's first profile, under its name if it was typed with one.
- The 6-series and the 6A-series keep the thickness form both have: 64 is
  64A and back. 66 has no such one and becomes 63A.

The `airfoil_profile` query does both (`family`, `designation`), and so does
`sketch.edit_airfoil`.

### Where the coefficients are from

The reports print the 6-series functions only in part. `conformal.rs` has them
as cosine series, which `tools/airfoil-mapping-fit.py` fits to published
ordinates of 6 % to 21 % sections (6 % to 15 % for the 6A-series), one set for
a family; the script prints the tables of the file. They are a fit of our own,
not taken from a program. How far the fitted family is from the ordinates it
was fitted to:

| Family | Largest | Mean square |
|---|---|---|
| 63, 64 | 0.000 006 | 0.000 002 |
| 65 | 0.000 045 | 0.000 009 |
| 66 | 0.000 009 | 0.000 002 |
| 63A, 64A, 65A | 0.000 032 | 0.000 006 |

(shares of the chord; 0.000 01 is 0.003 mm on 300 mm). The 65 stands out at the
rear of its thickest sections, where the ordinates themselves are uneven.

### References and tests of these families

`core/sketch/src/airfoil/families_tests.rs`; each tolerance is explained there.

| Section | Published coordinates | Within | Independent of the fit |
|---|---|---|---|
| 23012 | output of naca456, <https://www.pdas.com/output/naca23012.txt> | 0.000 013 | yes: closed formulas |
| 23112 | NACA Report 537, figure 8, <https://www.pdas.com/refs/rep537.pdf>, worked out by hand | 0.000 3 | yes: closed formulas |
| its mean line | <https://www.pdas.com/meanlines.html> | 0.000 001 | yes: closed formulas |
| 0012-63 | NACA Report 492, table I, <https://www.pdas.com/refs/rep492.pdf>, four decimals | 0.000 125 | yes: closed formulas |
| 63-212 | NACA Report 824, page 103, <https://ntrs.nasa.gov/citations/19930090976> | 0.000 04 | yes |
| 65-012, 66-012 | NACA Report 824, pages 83 and 86, all 25 stations from 0.5 % to 100 % | 0.000 1 | yes |
| 64-012 | NASA TM 4741, table I, <https://ntrs.nasa.gov/citations/19970008124> | 0.000 006 | yes |
| 63A010, 64A010, 65A010 | NACA Report 903, tables I and III and figure 2, <https://www.pdas.com/refs/rep903.pdf>, all 25 stations from 0.5 % to 100 % | 0.000 125 in front of 2.5 %, 0.000 07 from there on | yes |
| the 6A-series mean line | NACA Report 903, figure 3 | 0.000 011 | yes: closed formulas |
| 63A010 | output of naca456, <https://www.pdas.com/output/naca63a010.txt> | 0.000 016 | **no** |
| 63A409 | output of naca456 to 95 %, <https://www.pdas.com/output/naca63a409.txt> | 0.000 027 | mean line yes, thickness **no** |

The coefficients are fitted to tables made with naca456. Its own output for the
63A010 and the 63A409 therefore says only that the fit is good; that the
thicknesses are the published ones is what Reports 824 and 903 and TM 4741 say.
The 6A sections of Report 903 are up to 0.000 12 of the chord thinner at the
nose than the later program's, 0.04 mm on 300 mm.

The naca456 tables of the modified thickness forms 0012-34 and 0012-64 differ
by up to 0.000 083 from Report 492's formula, which is kept here. The leading
edge radius that Report 824 prints with the 63-212, 1.087 %, is larger than the
mapping's, 1.013 %; the ordinates, from 0.5 % of the chord on, agree.

## Another kind of profile

1. Its values and shape go into a file of their own, with `map_params` and
   `check`, as `NacaFourDigit` has.
2. A family with a thickness and a mean line implements
   `ThicknessOnMeanLine` and gets the offsets and the trailing edges from
   `Offsets`. A stored section implements `Surfaces` itself: both surfaces
   by the same station, starting at one point with opposite derivatives.
   `breaks` names the stations where a derivative jumps.
3. A variant of `AirfoilProfile` (its `type` in files and commands) and one
   line in each of its `match`es. The definition, presets, curves, matching
   and placement are then shared.

Name the slots by the rule above, so that the units and the percentages
follow.

## Sections from a file

`AirfoilProfile::File` (mitcad#6186, `file_section.rs`, its fit in
`file_fit.rs`) is the section of a Selig or Lednicer coordinate file (`.dat`,
`.txt`, `.csv`), kept in the design: a recompute and a reopened design need
no file. A command gives the file's text, a design file has the section:

```json
{"type": "file", "text": "…the file's lines…", "name": "Root section"}
{"type": "file", "name": "Root section", "points": 81, "deviation": 7.4e-06,
 "upper": [[0.0, 0.0], …], "lower": [[0.0, 0.0], …]}
```

- **Reading.** `FileSection::read` uses Insert Points' reader
  (`point_file.rs`), its layouts and its messages; Insert Points itself is
  unchanged. It returns the section, the layout and the reader's warnings.
- **Chord.** As Insert Points places an airfoil: the leading edge is the
  point of the smallest x, and the chord runs from there along the file's x
  axis to its largest x. The same file lies at the same place both ways. The
  leading edge of a cambered section can lie a little beside the origin its
  file was written from, and two files of one shape with other points can
  differ in it. `chord_end` is the end of that chord; a file's trailing edge
  need not be midway across it.
- **Upper and lower.** The upper surface is the one above, whichever the
  file lists first. Both run from the leading edge to the trailing edge.
- **No values.** The profile has no slots, so `map_params` calls nothing for
  it. The chord, incidence, pivot, place and a custom trailing edge are
  parameters as for any profile.
- **No designation.** `designation` is None whatever the file's name says or
  its shape is; `name` is only for showing. A designation applied as a
  preset replaces the whole section.

- **A blend.** `FileSection::from_curves` stores the curves of a section
  between two profiles, which no designation names, with the `stations` of
  their knots beside them: a wing's panel split where one profile runs into
  another ([wings.md](wings.md)). A wing fitted with it has the same curves to
  rounding.

### The fit

One smooth cubic curve is fitted round the whole section by least squares
and cut at the leading edge, so the two surfaces have one tangent and one
curvature at the nose. The leading edge and the two ends are met exactly.
The curves, not the points, are stored: a later change of the fit does not
change a design. The section's curves are the stored ones to rounding.

A point of the file is at most this far from its curve; the first the fit
reaches is taken, and `FileSection::deviation` is the distance it has:

| Share of the chord | On 300 mm |
|---|---|
| 0.000 01 | 0.003 mm |
| 0.000 05 | 0.015 mm |
| 0.000 2 | 0.06 mm |

One unit of the file's last decimal takes the place of a smaller one (0.03 mm
on 300 mm for four decimals). Points that scatter more are refused. Between
the points the shape is the smoothest one, so a file with few points round
the nose is less certain there than its deviation says.

A Selig and a Lednicer file with the same points give equal sections; files
of one shape with other points, and the same leading edge, are within the
sum of their tolerances of each other where the points are close enough
together to give the shape.

Each surface has 16, 32 or 64 equal spans of the station, which are among the
knots a generated profile's curves can have: `UnitSection::matched` puts a
file at one end of a wing and a generated profile at the other on one knot
vector. The parameter is close to `√x`, not exactly.

### Trailing edges of a file

All three apply. A wing has one kind of trailing edge at both ends, so a
file has to be able to end as the generated profile at the other end does.

| `type` | Section |
|---|---|
| `standard` | as measured: a point where the file's two ends are one (to 1e-9 of the chord), otherwise the segment between them |
| `sharp` | both ends moved to the point midway between them |
| `custom` | `thickness` laid off from that point, square to the direction between the two surfaces' ends |

The change of the ends fades with the eighth power of the station, `x⁴`, as
for the generated profiles: only `standard` is the measured shape unchanged.
A file with a sharp end and a generated profile with its finite standard end
have different edges: a tool that joins the two asks for `sharp` or `custom`.

### Replacing a source

`AirfoilDef::replaced_by_file` puts a file in the place of a stored
airfoil's profile, generated or from another file. The trailing edge's and
the placement's parameters stay, with their names, formulas and what uses
them, and the edges keep their names. It is all or nothing: with a file that
is refused, or a trailing edge the new section cannot have, the parameters
and the old definition stay as they are. `AirfoilDef::with_profile` gives the
same inputs for any other profile. The values of a replaced generated profile
are no longer used by the definition; the tool removes their parameters as
for any edit that drops a slot.

### What a file is refused for

| What | Allowed |
|---|---|
| layout | Selig or Lednicer, x from about 0 to 1; the reader's reason is given |
| decimals | three or more |
| points | five or more on each surface, 2000 or fewer in all |
| order | each surface from one edge to the other without turning back, to within 0.05 of the chord's end |
| outline | does not touch or cross itself, has a thickness |
| leading edge | round: a wedge has no common tangent |
| fit | within the tolerances above, and its curve does not cross itself |

A mistyped coordinate that keeps the order is part of the shape: the curve
goes through it, which the preview shows.

A stored section that is damaged is refused when it is used, so the rest of
the design opens.

A wing also refuses a file whose ends are apart by less than twice the
smallest edge at the wing's size, as it does for any trailing edge that is
too thin: `sharp` or `custom` takes such a file.

### Where a file goes in

Commands and queries take the text, never a path: `sketch.airfoil`,
`sketch.edit_airfoil`, a wing's profiles, and the query `airfoil_profile`
with `file`, which reads and checks without changing anything. The panels'
rows are in [app/COMMANDS.md](../app/COMMANDS.md) ("Airfoil profile rows").
The tests are `core/sketch/src/airfoil/file_section_tests.rs` (reading and fit),
`sketch_airfoil_file_6186_tests.rs` and `wing_file_6186_tests.rs` (commands),
`cli.airfoil_file` (real geometry) and the UI test `airfoil-file`. Every file in them is
synthetic.

## References and tests

- The formulas: NASA TM X-3284
  (<https://ntrs.nasa.gov/citations/19760003945>) and NASA TM 4741
  (<https://ntrs.nasa.gov/citations/19970008124>).
- `tools/airfoil-reference.py` computes points of 0012, 2412 and 4415 with
  50-digit arithmetic and shares no code with the evaluator. The tests
  (`core/sketch/src/airfoil/tests.rs`) hold what it prints. These are
  computed values, not a published table; the exact surfaces agree with them
  to 2e-12 of the chord.
- Points of 0012 and 6412 are from the published output of the public domain
  program naca456 (<https://www.pdas.com/output/naca0012.txt> and
  <https://www.pdas.com/output/naca6412.txt>), which has
  six decimals; the tests allow 1e-6 of the chord.
