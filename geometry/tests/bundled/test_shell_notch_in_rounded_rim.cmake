# SPDX-License-Identifier: MIT
# A tray with a round notch across its rounded rim shelled 2 inside, the rim's
# roundings of 1.5 closing up in the wall (mitcad#6133, port patch 6133):
# Sharp, Rounded and with a face's own thickness, the notch with its inside,
# the exact volume, every face meshed.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_notch_in_rounded_rim.cpp)
add_test(NAME geometry.shell_notch_in_rounded_rim COMMAND test_geometry_loft_shell shell_notch_in_rounded_rim)
set_tests_properties(geometry.shell_notch_in_rounded_rim PROPERTIES TIMEOUT 300)
