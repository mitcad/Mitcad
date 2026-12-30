# Materials as JSON and CSV files

Mitcad exports and imports materials as JSON and CSV files (mitcad#1213):
the Materials window's **Export…** and **Import…**, the commands
`export_materials` and `import_materials`
([reference/app-and-agents.md](../core/model-api/src/reference/app-and-agents.md), "Material properties").
The bundled material dataset is kept in the same JSON format
([third_party/material-properties](../third_party/material-properties/README.md)),
and so are MitCad's own woods and panels beside it
(`core/model-leaves/data/wood_materials.json`, [below](#the-woods-and-panels))
and MitCad's European grades (`core/model-leaves/data/european_materials.json`,
[below](#the-european-grades));
the entries' thermal conductivities, specific heats and the other values
the dataset lacks are MitCad's own, kept beside them
([below](#thermal-conductivities), [below](#mitcads-own-values)).
The model reads and writes them in `core/model-leaves/src/material_exchange.rs`;
[examples/materials.json](examples/materials.json) and
[examples/materials.csv](examples/materials.csv) are example files (the
model's tests read them).

Both formats hold the same fields and **state their units**: a value is
read in the unit the file names and converted into the model's (g/cm³,
MPa, °C, µm/(m·°C), W/(m·K), %, J/(kg·K)). An export writes the design's unit system (a metric
design MPa, g/cm³, µm/(m·°C), W/(m·K) and J/(kg·K), an inch design psi, lb/in³,
µin/(in·°F), BTU/(h·ft·°F) and BTU/(lb·°F); the elongation in % in both) and
temperatures in the unit the user prefers.

## Fields

| Field | Unit of | What it is |
|---|---|---|
| `id` | | The material's id where it was exported from. Written for people and tools; an import names materials by their names and makes ids of its own. |
| `name` | | The material's name (required). |
| `class` | | `metal`, `plastic` (General Plastic), `fdm_plastic`, `resin`, `wood` (mitcad#1552) or `other`. |
| `density` | density | Required for a material the import adds. |
| `youngs_modulus` | stress | Young's modulus, above 0. |
| `poissons_ratio` | | Poisson's ratio, above -1 and at most 0.5. |
| `yield_strength` | stress | The yield strength, above 0. |
| `tensile_strength` | stress | The (ultimate) tensile strength, above 0 (mitcad#3353). |
| `elongation` | strain | The elongation at break of a tensile test, a share of the gauge length, 0 or more (mitcad#5713): `7` in `%`, `0.07` as a `fraction`. |
| `tensile_strength_xy` | stress | A printed part's tensile strength along its layers, above 0: from printed specimens, lower than the raw plastic's `tensile_strength`, which a print strength study takes where this one is not given. |
| `tensile_strength_z` | stress | A printed part's tensile strength across its layers, above 0 (mitcad#5986): the printing materials' own. |
| `youngs_modulus_z` | stress | A printed part's Young's modulus across its layers, above 0 (mitcad#5986). |
| `stress_strain_curve` | stress | The stress–strain curve of a tensile test (mitcad#3353): `[strain, true stress]` points in order, the first the yield point the curve starts from; the strain is the total strain (no unit), the stress in the file's stress unit. [Below](#stress-strain-curves). |
| `endurance_limit` | stress | The stress amplitude a smooth specimen stands without end when it is fully reversed, above 0 (mitcad#6150). |
| `sn_curve` | stress | The S-N curve of a fatigue test (mitcad#6150): `[cycles, stress amplitude]` points in order. [Below](#s-n-curves). |
| `loss_factor` | | How fast a swing dies out in the material: twice its share of critical damping, above 0 and at most 1 (mitcad#7998). A CSV file has the column only when a material in it gives one. |
| `max_service_temperature` | temperature | The maximum service temperature, above absolute zero. |
| `thermal_expansion` | expansion | The coefficient of thermal expansion. |
| `thermal_conductivity` | conductivity | The thermal conductivity, above 0 (thermal simulation studies need it, mitcad#3277). |
| `specific_heat` | specific_heat | The specific heat capacity, above 0 (mitcad#5713). |
| `extruder_temperature` | temperature | The print settings' nozzle temperature (`temperature`). |
| `extruder_temperature_min`, `extruder_temperature_max` | temperature | The recommended nozzle temperature range (`nozzle_temperature_range_low`, `_high`), whole degrees. |
| `bed_temperature` | temperature | The print settings' bed temperature. |
| `source`, `material`, `grade`, `revision` | | Where the values came from: a dataset or a supplier's data sheet, its material, grade and the data's revision (the material's `reference`). A file that names a material, grade or revision names its source too. |
| `rubber_law` | | A rubber's law (mitcad#6434): `neo_hookean`, `mooney_rivlin` or `yeoh`. [Below](#rubber). |
| `rubber_c10`, `rubber_c01`, `rubber_c20`, `rubber_c30` | stress | The law's constants. |
| `rubber_curve` | stress | A rubber's tensile test: `[stretch, nominal stress]` points. |
| `rubber_shore_a` | | The Shore A hardness, 20 to 95, for a rough estimate. |
| `rubber_bulk_modulus` | stress | The bulk modulus, above the shear modulus. |
| `rubber_max_stretch` | | The largest stretch the constants hold for, above 1. |
| `machining_group` | | What it cuts like in CAM (mitcad#7215): a cutting group's word, `steel_1040`, `aluminium_6061`, ... ([the list](../core/model-api/src/reference/manufacturing.md#cam-the-stock-is-a-material-of-the-design)). Another word makes the material an error. |
| `machining_carbide_vc`, `machining_hss_vc`, `machining_carbide_drill_vc`, `machining_hss_drill_vc`, `machining_tap_vc` | | Its own cutting speeds, over its group's, always in m/min: carbide and HSS mills, carbide and HSS drills, taps. Above 0. |
| `machining_carbide_fz10`, `machining_hss_fz10`, `machining_carbide_drill_f10`, `machining_hss_drill_f10` | | Its own chip loads (mm per tooth) and drill feeds (mm per turn) at a 10 mm tool, always in mm. Above 0. |

A value that is not given is left out (JSON) or empty (CSV), never 0.
The printing values are the material's print settings, the same values as
the Materials window's Filament tab.

The units each quantity may be written in (any case, the symbols with
`µ`, `·`, `°` and `³` too):

| Quantity | Units |
|---|---|
| density | `g/cm3`, `kg/m3`, `lb/in3` |
| stress | `MPa`, `N/mm2`, `GPa`, `psi`, `ksi` |
| temperature | `C`, `F` |
| expansion | `um/(m*C)`, `um/(m*K)`, `1e-6/K`, `uin/(in*F)`, `1e-6/F` |
| conductivity | `W/(m*K)`, `W/(m*C)`, `BTU/(h*ft*F)` |
| strain | `%`, `percent`, `fraction` (`mm/mm`, `in/in`: a share of 1) |
| specific_heat | `J/(kg*K)`, `J/(kg*C)`, `kJ/(kg*K)`, `J/(g*K)`, `BTU/(lb*F)` |

## JSON

An object with `"format": "mitcad-materials"`, its `version` (1),
`units` (the unit of each quantity the file's materials use) and
`materials`, a list of objects with the fields above; the source, material,
grade and revision as one object, `reference`:

```json
{
  "format": "mitcad-materials",
  "version": 1,
  "units": {"stress": "MPa", "density": "g/cm3", "temperature": "C", "expansion": "um/(m*C)",
            "conductivity": "W/(m*K)", "strain": "%", "specific_heat": "J/(kg*K)"},
  "materials": [
    {"id": "custom1", "name": "Shop steel", "class": "metal", "density": 7.85,
     "youngs_modulus": 210000, "poissons_ratio": 0.3, "yield_strength": 235,
     "tensile_strength": 360, "elongation": 26,
     "stress_strain_curve": [[0.00112, 235], [0.02, 280], [0.15, 410]],
     "endurance_limit": 180, "sn_curve": [[1000, 324], [1000000, 180]],
     "max_service_temperature": 400, "thermal_expansion": 12,
     "thermal_conductivity": 50, "specific_heat": 460,
     "reference": {"source": "Mill sheet", "material": "S235JR", "grade": "JR"}},
    {"id": "custom2", "name": "Shop PLA", "class": "fdm_plastic", "density": 1.24,
     "max_service_temperature": 52, "thermal_expansion": 68,
     "extruder_temperature": 210, "extruder_temperature_min": 190, "extruder_temperature_max": 230,
     "bed_temperature": 60}
  ]
}
```

A newer version than the reader knows, another `format`, a field a
material does not have or a quantity's value without its unit is refused:
the file as a whole when it cannot be read at all, otherwise the material.

## CSV

A header of the fields above in any order, the name required; a column of
a quantity names its unit in brackets, `density [g/cm3]`, and is refused
without one. Commas or semicolons separate the fields (as Mitcad's other
CSV files), quotes as RFC 4180; one material per line:

```csv
id,name,class,density [g/cm3],youngs_modulus [MPa],poissons_ratio,yield_strength [MPa],tensile_strength [MPa],elongation [%],stress_strain_curve [MPa],endurance_limit [MPa],sn_curve [MPa],max_service_temperature [C],thermal_expansion [um/(m*C)],thermal_conductivity [W/(m*K)],specific_heat [J/(kg*K)],extruder_temperature [C],extruder_temperature_min [C],extruder_temperature_max [C],bed_temperature [C],source,material,grade,revision
custom1,Shop steel,metal,7.85,210000,0.3,235,360,26,"0.00112 235; 0.02 280; 0.15 410",180,1000 324; 1000000 180,400,12,50,460,,,,,Mill sheet,S235JR,JR,
custom2,Shop PLA,fdm_plastic,1.24,,,,,,,,,52,68,,,210,190,230,60,,,,
```

The same two materials in an inch design, temperatures in °F, as the
export writes them (12 significant digits):

```csv
name,density [lb/in3],youngs_modulus [psi],yield_strength [psi],max_service_temperature [F],thermal_expansion [uin/(in*F)]
Shop steel,0.283599242201,30457924.9233,34083.8683666,752,6.66666666667
```

## Rubber

A material with one of the `rubber_…` fields is a rubber or a TPU
(mitcad#6434), which a nonlinear study calculates by its law: neo-Hookean
(`rubber_c10`), Mooney–Rivlin (`rubber_c10`, `rubber_c01`) or Yeoh
(`rubber_c10`, `rubber_c20`, `rubber_c30`); without `rubber_law` it is
neo-Hookean. It gives one of three: the law's constants (with
`rubber_max_stretch` when it is known how far they hold); `rubber_curve`,
to which the constants are fitted; or `rubber_shore_a`, from which a rough
neo-Hookean stiffness follows (A. N. Gent, Rubber Chemistry and Technology
31 (1958)). A curve's points are the stretch (the length over the
undeformed length: 1 undeformed, 2 twice as long, below 1 pressed) and the
nominal stress (the force over the undeformed section), a list of pairs in
a JSON file and `1 0; 1.2 0.5; 2 1.5` in a CSV file's cell. A material whose
values give no usable law is not valid, and the message says why. The
export writes these columns to a CSV file only when a material in it is a
rubber.

```csv
name,density [g/cm3],rubber_law,rubber_c10 [MPa],rubber_c01 [MPa],rubber_curve [MPa],rubber_shore_a,rubber_max_stretch
Seal by its constants,1.2,mooney_rivlin,0.35,0.15,,,2
Seal by its test,1.2,mooney_rivlin,,,"1 0; 1.2 0.5; 1.6 1.1; 2 1.5",,
Foot by its hardness,1.2,neo_hookean,,,,70,
```

MitCad brings no rubber values: no public source of them with a license
that lets them be passed on was found, neither for a TPU 95A nor for a
common sealing rubber.

## Stress–strain curves

A material's stress–strain curve (mitcad#3353) is a list of points of a
tensile test, `[strain, stress]`: the strain the total strain (elastic and
plastic, no unit: 0.02 is 2 %), the stress the true stress, in the file's
stress unit like the other stresses. The first point is the yield point
the curve starts from; the strains grow from each point to the next and
the stress never falls (a flat stretch is perfectly plastic). At most 500
points. A JSON file writes the list as it is; a CSV file writes it in one
cell of `strain stress` pairs separated by semicolons, the cell quoted:
`"0.00112 235; 0.02 280; 0.15 410"`. A curve that is not valid (a strain
that does not grow, a stress that falls, a first stress of 0 or less, a
pair that is not two numbers) makes its material not valid. The nonlinear
studies' plastic bodies take a curve of the same form; whether each
point's strain grows by more than its stress over Young's modulus is
checked where the curve is used, with the modulus used there.

The bundled dataset gives no curves, and MitCad makes none up.

## S-N curves

A material's S-N curve (mitcad#6150) is a list of points of a fatigue test,
`[cycles, stress]`: how many fully reversed cycles a smooth, polished
specimen stands, and the stress amplitude, in the file's stress unit. The
cycles grow from each point to the next, from 1 up, and the stress falls; at
most 500 points. Between the points the curve is straight in the logarithms of
both. It is written as the stress–strain curve is: a list in JSON, one cell of
pairs in CSV, `1000 324; 1000000 180`. `endurance_limit` is the stress under
which the specimen never breaks; without one the curve goes on falling. A
fatigue study counts with both.

Give the curve of the mean, the one half of the specimens reach: the study's
Reliability lowers it from there. For a design curve that already has a margin
choose 50 % in Fatigue Settings, or the margin counts twice (19 % too low with
99 %).

The bundled dataset gives neither. A fatigue study estimates a steel's curve
from its tensile strength and says so; the estimate is never written into the
material.

## Import

Each material is checked on its own: one that is not valid (a value that
is not a number, out of its range, a quantity without its unit, no name, a
new material without a density) is reported with its line (CSV) or its
place in the list (JSON, from 1), its name and the reason, and the others
are imported. A material whose name is there already (the design's own
and the built-in ones it shows, or the library's items) is decided once
for the file: keep the one that is there, replace its values with the
file's (the values the file does not give stay; a built-in one gets a
material of the design in its place) or keep both (the file's numbered,
`Steel (2)`). The import is one undo step, "Import Materials".

## The woods and panels

MitCad's own part of the bundled dataset (mitcad#1552, GitHub
mitcad/Mitcad#211): 11 solid woods and 7 wood-based panels in the class
Wood, `core/model-leaves/data/wood_materials.json`, MIT like MitCad's code,
compiled into the model beside the third-party dataset
(`core/model-leaves/src/material_dataset.rs`). The entries came from a user's
contribution, the beech from a user's wish (mitcad#7578); each value was
checked against the public source its `reference` names (9.11.2026, the
beech 28.12.2026) before it went in, and a value the source
does not give is left out (no Young's modulus for the panels, no other
property for any of them; mitcad#5713 added the panels' moduli and the
thermal values from other public sources, [below](#mitcads-own-values)).
The values are typical ones; the application says
to check them against the supplier's data.

| Id | Name | Density | Young's modulus | Source |
|---|---|---|---|---|
| `panel/chipboard` | Chipboard | 611 kg/m³ | | OEKOBAUDAT, "Particleboard, uncoated" (Sonae Arauco, EPD-SON-20160209-IBA1-EN, dataset `184c72f0-002d-42d3-895f-4f2b0f7e7de5`, version 00.02.000): gross density |
| `panel/mdf_raw` | MDF - raw | 736 kg/m³ | | OEKOBAUDAT, "Medium Density Fibreboards EGGER MDF" (EPD-EGG-20200250-IBC3-DE, dataset `d539acfd-9bcf-439d-9c38-18223eac7def`, version 00.07.000): gross density, uncoated |
| `panel/osb3` | OSB/3 | 610 kg/m³ | | EGGER OSB 3 JAS TOP brochure, technical data: mean density of a 15 mm board (±20 kg/m³) |
| `panel/plywood_birch` | Plywood - birch | 680 kg/m³ | | WISA, sizes, thicknesses and weights (wisa.com): birch plywood, ±50 kg/m³ |
| `panel/plywood_eucalyptus` | Plywood - eucalyptus | 600 kg/m³ | | S&J Woods (sj-woods.co), Eucalyptus Throughout Hardwood Plywood: average density, approx. |
| `panel/plywood_pine` | Plywood - pine | 500 kg/m³ | | Plytech, Teco Radiata Structural data sheet (plytech.co.nz): average density |
| `panel/plywood_spruce` | Plywood - spruce | 460 kg/m³ | | WISA, sizes, thicknesses and weights (wisa.com): spruce plywood, ±50 kg/m³ |
| `wood/beech` | Wood - Beech | 710 kg/m³ | 14.31 GPa | The Wood Database ([European beech](https://www.wood-database.com/european-beech/)), European beech (Fagus sylvatica) |
| `wood/birch` | Wood - Birch | 690 kg/m³ | 13.86 GPa | The Wood Database (wood-database.com), yellow birch (Betula alleghaniensis) |
| `wood/cedar` | Wood - Cedar | 370 kg/m³ | 7.66 GPa | The Wood Database, western red cedar (Thuja plicata) |
| `wood/cherry` | Wood - Cherry | 560 kg/m³ | 10.3 GPa | The Wood Database, black cherry (Prunus serotina) |
| `wood/douglas_fir` | Wood - Douglas Fir | 510 kg/m³ | 12.17 GPa | The Wood Database, Douglas fir (Pseudotsuga menziesii) |
| `wood/eucalyptus` | Wood - Eucalyptus | 820 kg/m³ | 18.76 GPa | The Wood Database, blue gum (Eucalyptus globulus) |
| `wood/maple` | Wood - Maple | 705 kg/m³ | 12.62 GPa | The Wood Database, hard maple (Acer saccharum) |
| `wood/oak` | Wood - Oak | 755 kg/m³ | 12.15 GPa | The Wood Database, American white oak (Quercus alba) |
| `wood/pine` | Wood - Pine | 550 kg/m³ | 10.08 GPa | The Wood Database, Scots pine (Pinus sylvestris) |
| `wood/teak` | Wood - Teak | 655 kg/m³ | 12.28 GPa | The Wood Database, teak (Tectona grandis) |
| `wood/walnut` | Wood - Walnut | 610 kg/m³ | 11.59 GPa | The Wood Database, black walnut (Juglans nigra) |

The Wood Database gives a wood's average dried weight and elastic modulus
at 12 % moisture content. The contribution named the particleboard
"Chipboard P5"; its source is an average of uncoated particleboard of all
use classes, not of class P5, so the entry is named Chipboard.

The beech is European beech (Fagus sylvatica), the beech of European
timber yards; the American beech (Fagus grandifolia) is another species. Its
page gives a specific gravity of 0.71 at 12 % moisture content, which its
710 kg/m³ agrees with. The sources of MitCad's own values that name their
species ([below](#mitcads-own-values)) give no European beech, so its
thermal conductivity, Poisson's ratio and strengths are listed as missing;
its specific heat and thermal expansion are those of wood in general.

Each entry has a look of its own in the appearance library. The oak's,
walnut's and maple's are colours only; each of the others has a texture set
of its own that MitCad ships, laid along the grain
([the textures](../core/model-base/textures/README.md)):
`panel_chipboard`, `panel_mdf`, `panel_osb`,
`plywood_birch`, `plywood_eucalyptus`, `plywood_pine`, `plywood_spruce`,
`wood_beech`, `wood_birch`, `wood_cedar`, `wood_cherry`, `wood_douglas_fir`,
`wood_eucalyptus`, `wood_maple`, `wood_oak`, `wood_pine`, `wood_teak`,
`wood_walnut`; all of the class Wood.

**Licence policy** ([development.md](development.md#licence-policy)): the
file holds single published figures, a density and a modulus per material,
with the source each comes from; no text, table layout or image of a source
is copied. The two OEKOBAUDAT datasets state their licence type as free
of charge for all users and uses, without access or use restrictions, and
OEKOBAUDAT allows its data to be passed on with the source credited, which
each entry's `reference` does. The manufacturers' figures (EGGER, WISA,
S&J Woods, Plytech) are the published properties of their products, cited
as such. The Wood Database reserves the rights to its pages and gives no
licence for its data; what the file takes from it is two measured physical
values per species (facts, not its expression), credited, not its text,
pictures or arrangement.

## Thermal conductivities

The third-party dataset gives no thermal conductivity. MitCad keeps its
own (mitcad#3333) in `core/model-leaves/data/thermal_conductivity.json`, MIT
like MitCad's code: one value in W/(m·K) per dataset entry id, which the
model adds to the entry when it reads the dataset
(`core/model-leaves/src/material_dataset.rs`); the dataset's own file is not
changed. The values are typical published figures of public sources
(handbook values as material data sites reproduce them, mills' and alloy
makers' data sheets, polymer reference tables), near room temperature or,
for the stainless steels, at 100 °C as those sources give them. An entry no public source was
found to give a value for is listed under `missing` and has none: no
value is guessed or taken from a similar alloy. A test checks that every
entry is either given or listed. The values of mitcad#3333 are these; the
ones mitcad#5713 added, each with its source in the file, are listed in
[material-values.md](material-values.md#thermal-conductivity-added-by-mitcad5713).

| Entries | W/(m·K) |
|---|---|
| Aluminum 2014 T6, T651; 6061 T4 | 154 |
| Aluminum 2024 T4 | 121 |
| Aluminum 5052 H32 | 138 |
| Aluminum 5083 H116, H321, H32 | 117 |
| Aluminum 6061 T6 | 167 |
| Aluminum 7075 T6, T651 | 130 |
| Carbon steel AISI 1020, every condition | 51.9 |
| Carbon steel ANSI 1045, every condition | 49.8 |
| Low-alloy steel AISI 4130, every condition | 42.7 |
| Low-alloy steel AISI 4140, every condition | 42.6 |
| Inconel 625 | 9.8 |
| Inconel 718 | 11.4 |
| Monel 400 | 21.8 |
| Monel K-500 | 17.2 |
| Stainless steel AISI 302, 304, 304L | 16.2 |
| Stainless steel AISI 316, 316L | 16.3 |
| Stainless steel AISI 410 | 24.9 |
| Stainless steel AISI 430 | 26.1 |
| Stainless steel Alloy 2205 | 19 |
| Titanium Pure, Grade 2 | 16.4 |
| Titanium Ti-5Al-2.5Sn | 7.8 |
| Titanium Ti-6Al-4V, Grade 5 and ELI Grade 23 | 6.7 |
| ABS | 0.17 |
| PLA | 0.13 |
| Nylon | 0.25 |
| Polycarbonate | 0.2 |

**Missing** (no value, since mitcad#5713 filled the others): the carbon
steel ASTM A516; the low-alloy steels ASTM A514 (its source gives a range,
not a value), A517, A533, A588 (a range too), A633, A656, A710, HY-80 and
HY-100; and the woods beech and eucalyptus (blue gum). A user can give any
of them on the material made from the entry.

## Tensile strengths

The third-party dataset's entries have their tensile strengths
(mitcad#3353): the dataset's ultimate strengths (`ult_str`, psi), added
to its converted file `third_party/material-properties/materials.json`
from the source files of the same commit
([its README](../third_party/material-properties/README.md), which also
lists the values of the dataset corrected here). No value
is guessed or taken from a similar alloy; the entries without one are
listed in `core/model-leaves/src/material_dataset.rs`
(`TENSILE_STRENGTH_MISSING`), and a test checks that every entry is given
or listed and that no tensile strength is below its entry's yield
strength.

**Missing** (no value): the low-alloy steels HY-80 and HY-100 (the source
gives none); ASTM A533 Class 3, whose source value (10 000 psi) is below
its own yield strength (83 000 psi), a slip of the source, so it is left
out rather than corrected by a guess; and the woods and panels, whose
sources give no tensile strength. No entry has a stress–strain curve: the
sources give none. A user can give any of them on the material made from
the entry.

## MitCad's own values

Beside the thermal conductivities, MitCad keeps its own values of every
property the dataset's files leave out where a public source gives one
(mitcad#5713), one file per property in `core/model-leaves/data/`, MIT like
MitCad's code: `thermal_expansion.json`, `specific_heat.json`,
`max_service_temperature.json`, `youngs_modulus.json`,
`poissons_ratio.json`, `loss_factor.json` (mitcad#7998), `yield_strength.json`, `elongation.json`,
`tensile_strength.json` and `thermal_conductivity.json`, and for the
printing materials a printed part's values along and across its layers
(mitcad#5986), `tensile_strength_xy.json`, `tensile_strength_z.json` and `youngs_modulus_z.json`. Each file names
its property and unit, lists its sources (the publisher, the document and
its address) and gives each value by entry id with the key of its source
and, when the source writes it in another unit (µin/(in·°F),
BTU/(lb·°F), ksi), that unit, as the source writes it; the model converts
it when it reads the file (`core/model-leaves/src/material_dataset.rs`,
`SUPPLEMENTS`) and adds it to an entry that does not give the property
itself. An entry no public source was found to give a value for is listed
under `missing` and has none: no value is guessed, computed from others
or taken from another alloy or material (an alloy's value goes to each of
its tempers when the source gives one for the alloy). Tests check that
every entry has each property or is listed as missing, that each value
names a listed source and reads in its unit, how many entries have
each property, and that every value of the metals, printing materials and
woods is one its family of materials can have
(`core/model-leaves/src/material_values_tests.rs`), so that a slip of a decimal
place fails.

| Property | Unit | What it is | Entries with one (of 137) |
|---|---|---|---|
| Young's modulus | MPa | The modulus of elasticity in tension; the panels' the bending modulus | 137 |
| Poisson's ratio | | The ratio of lateral to axial strain; a wood's an [assumption](material-values.md#poissons-ratio) | 132 |
| Loss factor | | How fast a swing dies out in the bare material (mitcad#7998): twice its share of critical damping; a metal's the [order of size](material-values.md#loss-factor-mitcad7998) only | 101 |
| Yield strength | MPa | The yield strength (a metal's 0.2 % offset one) | 112 |
| Tensile strength | MPa | The ultimate tensile strength | 116 |
| Elongation at break | % | The elongation of a tensile test at break, of the gauge length | 114 |
| Tensile strength across layers | MPa | A printed part's tensile strength along the build direction, its layer adhesion (mitcad#5986; printing materials only) | 4 |
| Young's modulus across layers | MPa | A printed part's Young's modulus along the build direction (mitcad#5986; printing materials only) | 4 |
| Maximum service temperature | °C | The highest temperature of continued service a source states | 60 |
| Coefficient of thermal expansion | µm/(m·°C) | The mean linear expansion near room temperature | 116 |
| Thermal conductivity | W/(m·K) | The heat flow through a unit cube for a unit temperature difference | 119 |
| Specific heat capacity | J/(kg·K) | The heat a kilogram takes for a degree, near room temperature | 108 |

The values, their sources and conditions and the entries left without
one, property by property: [material-values.md](material-values.md). The
dataset's own file gives the elongation of 108 entries (the source's
`elongation`, [its README](../third_party/material-properties/README.md));
the others come from these files. No entry has a stress–strain curve: no
public source found publishes one for these materials, and none is made
up.

## The European grades

The third part of the bundled dataset (mitcad#7235): 56 materials as they are
ordered in Europe, `core/model-leaves/data/european_materials.json`, MitCad's
own data under MIT, compiled into the model
(`core/model-leaves/src/european_materials.rs`).

| Entries | Grades |
|---|---|
| `en_steel/…` | S235JR, S275JR, S355J2, S355MC, S420MC, S500MC, S700MC, DC01, DX51D+Z, P235GH, P265GH, C15E, C45 +N, C45 +QT, 42CrMo4 +QT, 34CrNiMo6 +QT, 16MnCr5, 11SMnPb30 |
| `en_stainless/…` | 1.4301, 1.4307, 1.4401, 1.4404, 1.4571, 1.4016, 1.4462 |
| `en_castiron/…` | EN-GJL-200, EN-GJL-250, EN-GJS-400-15, EN-GJS-500-7 |
| `en_aluminum/…` | EN AW-1050A H14, EN AW-5754 H22, EN AW-5083 H111, EN AW-6060 T66, EN AW-6082 T6, EN AW-7075 T651, EN AC-42100 T6 |
| `en_copper/…` | Cu-ETP R250, CuZn39Pb3 R430, CuZn37 R350, CuSn8 R450, CuSn12-C |
| `en_plastic/…` (General Plastic) | POM-C, PA6, PA66, PA66-GF30, PE-HD, PE-UHMW, PP-H, PVC-U, PTFE, PEEK, PMMA, PC, PET |
| `en_timber/…` (Wood, along the grain) | C24, GL24h |

The file's `materials` are in the format above, each `reference` naming the
grade with its number and what its strengths are (`Hot rolled; least
strengths, up to 16 mm thick`), which a material made from the entry keeps and
an export writes. What the format has no fields for stands beside them:

- `sources`: the publisher, document, edition or date and address, by a short key.
- `details`, by entry id: `look` (its appearance in the appearance library),
  `names` (the other names a search finds it by: the number, older names and the
  usual American counterpart, which lends no value), `values` and `missing`.
- `values`, by property: the `source`'s key and the value's `kind`, `minimum`
  (the least one a standard or maker promises), `typical` or `characteristic` (a
  timber's: 95 of 100 pieces have more); `of` (`thickness` or `diameter`), `from` and
  `to`, the sizes in mm it holds for; `gauge`, an elongation's gauge length (`A`,
  `A80`, `A50`).
- `missing`: the properties no public source gives for the grade. None is
  computed, guessed or taken from a similar grade.

The values, their sources, what they hold for and why some are missing:
[material-values.md](material-values.md#european-grades-mitcad7235). Tests check
that each entry gives or lists each property and each value has its source
(`european_materials.rs`), and that every value is one its family can have
(`material_values_tests.rs`).

The grades can be listed by region: European, or American (the third-party
dataset's metals). The printing materials, woods and panels are of no region.
The built-in materials keep their values, and a material made from an entry of
any part stays as it was made.

**Licence policy** ([development.md](development.md#licence-policy)): the file
holds single published figures, each credited to its source. No text, table
layout or picture of a source is copied and no standard's text is quoted; the
sources are makers' and stockholders' data sheets, associations' and research
publications anyone can read. A maker is named only in the list of sources.

## The built-in materials' values

Each built-in material takes the properties and the source of an entry
(mitcad#5713, `core/model-leaves/src/material.rs`, `BUILT_IN_DATASET`), as the
built-in woods and panels do; it keeps its id, name, look and density:

| Built-in | Entry |
|---|---|
| Steel (the default material) | `carbonsteel/astm_a36/default` |
| Stainless Steel | `stainlesssteel/aisi_304/default` |
| Cast Iron | `castiron/astm_a159/g2500` |
| Aluminum | `aluminum/6061/t6` |
| Titanium | `titanium/ti-6al-4v/grade_5` |
| ABS Plastic, PLA Plastic, Nylon, Polycarbonate | `3dprinting/abs/default`, `pla`, `nylon`, `polycarbonate` |
| Alloy Steel 4140 | `lowalloysteel/aisi_4140/annealed` |
| Stainless Steel 316 | `stainlesssteel/aisi_316/default` |
| Aluminum 7075 | `aluminum/7075/t6` |
| Copper, Brass, Glass, Water, Resin - Standard, Steel 1040, POM | MitCad's own entries of their ids (`core/model-leaves/data/built_in_materials.json`): C11000 copper, C26000 brass, soda-lime float glass, water at 20 °C, a standard photopolymer resin, AISI 1040 carbon steel, acetal copolymer (POM-C) |
| Carbon Fiber, Wood - Balsa, Wood - Spruce | MitCad's own entries of their ids too (mitcad#7196): typical densities, 1.6, 0.16 and 0.45 g/cm³, round figures that no published source is cited for, and for the woods the thermal values of wood in general |

Steel 1040, Alloy Steel 4140, Stainless Steel 316, Aluminum 7075 and POM are
built in since mitcad#7215, so that what the CAM has speeds for is there for
bodies too. A design's own material of one of these names opens as it was.

The densities stay the built-ins' where the entry's differs only by its
rounding (the dataset gives lb/in³ to three decimals). Titanium's changed
from 4.51 g/cm³, unalloyed titanium's, to 4.43 g/cm³, Ti-6Al-4V's, whose
values it now takes; a titanium body's mass is 1.8 % lower. Three keep
theirs although the entry's differs by more than rounding: Steel's 7.85
g/cm³ against ASTM A36's 7.83 (0.2 %; the conventional figure, and every
body without a material is steel's), Cast Iron's 7.2 against the gray
iron entry's 7.31 (1.5 %) and Nylon's 1.14 against the printing
material's 1.11 (3 %): each is its material's common figure, and a
change would change the mass of existing designs for a difference within
the spread of the material family.

Every built-in material has Young's modulus, Poisson's ratio, the thermal
conductivity, the thermal expansion and the specific heat, except where no
public source gives one: Water (a liquid: no Young's modulus or Poisson's
ratio, and only a volumetric expansion), Resin - Standard's, POM's and Wood -
Pine's Poisson's ratio, and Plywood - birch's and MDF - raw's
thermal expansion and specific heat. Carbon Fiber has only its
density, and Wood - Balsa and Wood - Spruce have no Young's modulus,
Poisson's ratio or thermal conductivity: give a copy the values of your
material for a study.

What each one cuts like is in `core/model-leaves/data/machining.json`, by its
alloy ([cam.md](cam.md#what-a-material-cuts-like)).
