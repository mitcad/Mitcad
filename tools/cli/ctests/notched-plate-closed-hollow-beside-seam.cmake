# SPDX-License-Identifier: MIT
# Closed Shell (walls 0.24, no face removed) of a spline plate with a notch
# beside the closing point of its outline, the side's seam, drafted and not
# (mitcad#3576, port patch 3576), with the real kernel: one body each, and
# away from the notch the same walls as the plate shelled without the notch
# (tests/notched_plate_closed_hollow_beside_seam.json).
add_test(NAME cli.notched_plate_closed_hollow_beside_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/notched_plate_closed_hollow_beside_seam.json")
set_tests_properties(cli.notched_plate_closed_hollow_beside_seam PROPERTIES TIMEOUT 600)
