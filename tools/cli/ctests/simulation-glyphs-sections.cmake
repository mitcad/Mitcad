# SPDX-License-Identifier: MIT
# Glyphs, probes, sections and local mesh sizes on whole bodies (mitcad#3881)
# on the real kernel: simulation_glyphs gives a cantilever study's support and
# loads; probes kept with the study leave its results current and are
# labeled in simulation_field (one outside the bodies with no value);
# sections across x by their share and across z through a point, refused in
# words without a normal, past the bodies or with both an origin and a
# share; a 5 mm size on the whole body of a 10 mm study meshes it as a 5 mm
# study does.
add_test(NAME cli.simulation_glyphs_sections
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_glyphs_sections.json")
