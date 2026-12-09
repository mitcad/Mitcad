# SPDX-License-Identifier: MIT
# A closed Shell with an outside thickness of a spline extrusion whose single
# top edge is chamfered: the chamfer band one closed face with its seam at
# the side's seam (mitcad#3879, port patch 3879, after mitcad#3844). Shell 77
# outside with no face removed is ok, the body's four faces inside and their
# four offsets outside (tests/shell_outside_closed_chamfer_band_at_a_seam.json).
add_test(NAME cli.shell_outside_closed_chamfer_band_at_a_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_outside_closed_chamfer_band_at_a_seam.json")
set_tests_properties(cli.shell_outside_closed_chamfer_band_at_a_seam PROPERTIES TIMEOUT 300)
