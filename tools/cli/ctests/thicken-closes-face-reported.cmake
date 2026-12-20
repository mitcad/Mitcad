# SPDX-License-Identifier: MIT
# Thicken of the U sheet of cli.offset_surface_closes_face_reported (mitcad#5488,
# follow-up of mitcad#5408): 0.5 and 0.9 inward and 1 and 3 outward give the U's
# wall with exact volumes and boxes, 1, 1.1 and 3 inward fail the feature naming
# the bottom the thickness closes, and no solid is made
# (tests/thicken_closes_face_reported.json).
add_test(NAME cli.thicken_closes_face_reported
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/thicken_closes_face_reported.json")
set_tests_properties(cli.thicken_closes_face_reported PROPERTIES TIMEOUT 300)
