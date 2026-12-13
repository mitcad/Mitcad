# SPDX-License-Identifier: MIT
# A sharp closed shell of a block with a boss whose foot runs past the
# block's side: where the boss's rim crosses the block's top edge the moved
# surfaces have no common point, so the boss is left solid and the block
# hollowed exactly (mitcad#4467).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_boss_past_side.cpp)
add_test(NAME geometry.shell_boss_past_side COMMAND test_geometry_loft_shell shell_boss_past_side)
set_tests_properties(geometry.shell_boss_past_side PROPERTIES TIMEOUT 300)
