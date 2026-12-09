# SPDX-License-Identifier: MIT
# A closed Shell of a spline extrusion whose single top edge is chamfered:
# the chamfer band one closed face with its seam at the side's seam
# (mitcad#3844, port patch 3844, after mitcad#3725). Shell with no face
# removed is ok (tests/shell_closed_chamfer_band_at_a_seam.json).
add_test(NAME cli.shell_closed_chamfer_band_at_a_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_closed_chamfer_band_at_a_seam.json")
set_tests_properties(cli.shell_closed_chamfer_band_at_a_seam PROPERTIES TIMEOUT 300)
