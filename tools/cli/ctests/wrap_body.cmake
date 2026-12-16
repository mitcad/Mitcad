# SPDX-License-Identifier: MIT
# Wrap Body (mitcad#5024) on the real kernel: a 20 x 10 x 2 mm plate wrapped
# at R = 50 mm into a 0.4 rad cylinder segment of 408 mm3 with exact
# cylinders of radius 50 and 52, its neutral face's 200 mm2 kept; a plate
# wrapped to a sixth of a turn and closed into a ring by Circular Pattern
# about the same axis; the refusals in words.
add_test(NAME cli.wrap_body COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wrap_body.json")
set_tests_properties(cli.wrap_body PROPERTIES TIMEOUT 600)
