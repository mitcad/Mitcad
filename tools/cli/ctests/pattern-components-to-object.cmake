# SPDX-License-Identifier: MIT
# Rectangular Pattern of components with Distance Type To Object (mitcad#6559,
# GitHub mitcad/Mitcad#1914), with the real kernel: a component patterned 4
# times from its own side to 2 mm before a construction plane of another
# component, spaced again when the plane moves and when the component is
# replaced by a wider one (tests/pattern_components_to_object.json).
add_test(NAME cli.pattern_components_to_object
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/pattern_components_to_object.json")
set_tests_properties(cli.pattern_components_to_object PROPERTIES TIMEOUT 120)
