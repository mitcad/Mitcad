# SPDX-License-Identifier: MIT
# A cylinder's top loop (its rim and a notch's edge, the notch shallower
# than the rounding is wide) rounded with a variable radius before three
# holes are cut (mitcad#3383, port patch 3383): the rounding is ok with the
# geometry kernel's volume and a valid body, the holes cut, and the body
# turned about two axes keeps its volume (the stress corpus' two items of
# a variable fillet before a cut, rebuilt with MitCad's commands).
add_test(NAME cli.fillet_variable_rim_over_shallow_notch
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_variable_rim_over_shallow_notch.json")
add_test(NAME cli.fillet_variable_rim_over_shallow_notch_turned
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_variable_rim_over_shallow_notch_turned.json")
set_tests_properties(cli.fillet_variable_rim_over_shallow_notch cli.fillet_variable_rim_over_shallow_notch_turned
  PROPERTIES TIMEOUT 300)
