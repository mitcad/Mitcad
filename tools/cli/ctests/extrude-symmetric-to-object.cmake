# SPDX-License-Identifier: MIT
# Extrude both ways up to an object with the real kernel (mitcad#6958): up to
# the face of another component, followed when it moves, also to the other
# side of the sketch; an offset; and up to bodies of the same component
# (tests/extrude_symmetric_to_object.json).
add_test(NAME cli.extrude_symmetric_to_object
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/extrude_symmetric_to_object.json")
set_tests_properties(cli.extrude_symmetric_to_object PROPERTIES TIMEOUT 100)
