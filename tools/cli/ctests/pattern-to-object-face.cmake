# SPDX-License-Identifier: MIT
# Rectangular Pattern To Object with a body's face as the object (mitcad#3439,
# after mitcad#3316), with the real kernel: a 10 mm boss joined on a 100 mm
# plate patterned 5 times from its side face to the plate's far side face,
# the last copy flush with it; the plate made 150 mm long, the copies spread
# evenly up to it again on recompute (tests/pattern_to_object_face.json).
add_test(NAME cli.pattern_to_object_face
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/pattern_to_object_face.json")
set_tests_properties(cli.pattern_to_object_face PROPERTIES TIMEOUT 120)
