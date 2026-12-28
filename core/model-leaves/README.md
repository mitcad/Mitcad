# mitcad-model-leaves

The lowest layer of the MitCad model (mitcad#6408): calculations, tables and
stored types that the model's core uses and that use nothing of it. It was
taken out of `core/model` so that the two compile apart.

| Modules | What they hold |
|---|---|
| `mesh_tools`, `exchange` (`stl`, `edges`, `orient`), `features::mesh_convert`, `features::envelope` | Triangle meshes: repair, decimation, offsets, sections, regions, surface fits, relief, print orientation, STL, meshes turned into faces, the shrink wrap |
| `point_cloud_files`, `point_cloud_store`, `point_cloud_tools` | Point cloud files and their chunks, filters, matching, reconstruction, terrain |
| `material`, `material_rubber`, `material_dataset`, `european_materials`, `material_exchange`, `material_units` | Materials, a rubber's law, the bundled data (`data/`), their files and units |
| `print_profile`, `print_library`, `print_purge`, `print_fits`, `print_analysis`, `print_files` (`installed`, `filaments`, `source`), `print_colour` | Print profiles and libraries, purge volumes, printed fits, the print analysis, and what of the slicers' files needs no design |
| `tables`, `tables_csv`, `parameters_csv`, `parameter_groups`, `parameter_forms`, `order_list`, `supplier_shops`, `supplier_part` | Stored tables and parameter tables, order lists, suppliers' articles |
| `features` (`gear_profile`, `pulley_profile`, `drives`, `shaft_spline::profile`, `shaft_groove::tables`, `bearing_sizes`, `hole_sizes`, `thread_table`, ...), `thread_library`, `thread_recognition` | Tooth profiles, belt and chain drives, sizes of holes, bearings, threads, ring grooves and keyways |
| `sheet` (`allowance_table`, `bead`, `process`, `punch`), `sheet_side` | Sheet metal's tables and stamped shapes |
| `curvature_comb`, `surface_analysis`, `accessibility`, `assembly_path`, `motion_search`, `assembly_cut`, `measure_axes` | Analyses on curves, samples and meshes |
| `drawing` (table, hatch, edge break and text style definitions), `file::part_numbering`, `dressup_record`, `length_text` | Small stored definitions, a length as messages write it |

`mitcad-model` re-exports every module at its old path
(`mitcad_model::mesh_tools`, `mitcad_model::features::gear_profile`, ...), so
the crates above name them as before.

## What belongs here

Code that takes numbers, meshes, curves and stored values. Not here: anything
that knows a document (`Document`, `DocState`), the feature list, a feature's
evaluation or a `GeomRef`. What the kernel's trait takes or gives goes one
crate lower, into `mitcad-model-base`. No dependency on `mitcad-sketch`: plane
curves and the fits' B-spline helpers are in `mitcad-geom2d`, so that this
crate and the sketch compile side by side.

An item that the model wants for itself alone is `pub` here, since another
crate cannot see less; the model's re-export keeps the narrower visibility.

## Tests

The unit tests moved with their code: `cargo test -p mitcad-model-leaves`, the
ctest `core.model_leaves`. The model's tests of the same behaviour through a
document stay in `core/model` and `core/model-tests`.
