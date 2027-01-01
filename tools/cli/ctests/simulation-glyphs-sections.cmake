# SPDX-License-Identifier: MIT
# Glyphs, probes, sections and local mesh sizes on whole bodies (mitcad#3881)
# on the real kernel: simulation_glyphs gives a cantilever study's support and
# loads; probes kept with the study leave its results current and are
# labeled in simulation_field (one outside the bodies with no value);
# sections across x by their share and across z through a point, refused in
# words without a normal, past the bodies or with both an origin and a
# share; a 5 mm size on the whole body of a 10 mm study meshes it as a 5 mm
# study does; the elements' edges, a grid and the supports and loads over the
# results, going with the shape, and the glyphs of a load or a support before
# it is in its study the same as after (mitcad#6728); the von Mises stress along
# a long edge falls from the support to the free end and is what the probes read
# there (mitcad#8145).
add_test(NAME cli.simulation_glyphs_sections
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_glyphs_sections.json")
