# SPDX-License-Identifier: MIT
# Shell of a spline plate with its top removed and a notch 0.0001 from the
# closing point of its outline, the side's seam (mitcad#3443, port patch
# 3443), with the real kernel: one body, and away from the notch the same
# walls as the plate shelled without the notch
# (tests/notched_plate_hollowed_beside_seam.json).
add_test(NAME cli.notched_plate_hollowed_beside_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/notched_plate_hollowed_beside_seam.json")
set_tests_properties(cli.notched_plate_hollowed_beside_seam PROPERTIES TIMEOUT 300)
