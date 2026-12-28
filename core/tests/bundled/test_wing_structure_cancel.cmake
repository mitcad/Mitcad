# SPDX-License-Identifier: MIT
# A cancel stops a Wing Structure of hundreds of ribs while it is computed
# and leaves the design as it was (mitcad#7196). The times of a large one
# are cli.wing_structure_performance's.
target_sources(test_core_bridge PRIVATE tests/test_wing_structure_cancel.cpp)
add_test(NAME core.wing_structure_cancel COMMAND test_core_bridge wing_structure_cancel)
set_tests_properties(core.wing_structure_cancel PROPERTIES TIMEOUT 100)
