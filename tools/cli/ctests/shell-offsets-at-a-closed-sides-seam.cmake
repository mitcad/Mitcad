# SPDX-License-Identifier: MIT
# Closed shells whose inward offset meets a spline extrusion's seam
# (mitcad#3725, port patch 3725, two stress corpus items traced in
# mitcad#3587): a chamfer band whose two faces end at the side's seam, and a
# hole breaking through a plate's leaning side beside its seam. Shell with no
# face removed is ok on both
# (tests/shell_chamfer_band_ending_at_a_seam.json,
# tests/shell_hole_opening_a_side_beside_its_seam.json).
add_test(NAME cli.shell_chamfer_band_ending_at_a_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_chamfer_band_ending_at_a_seam.json")
set_tests_properties(cli.shell_chamfer_band_ending_at_a_seam PROPERTIES TIMEOUT 300)
add_test(NAME cli.shell_hole_opening_a_side_beside_its_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_hole_opening_a_side_beside_its_seam.json")
set_tests_properties(cli.shell_hole_opening_a_side_beside_its_seam PROPERTIES TIMEOUT 300)
