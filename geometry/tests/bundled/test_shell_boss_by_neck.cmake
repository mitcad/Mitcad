# SPDX-License-Identifier: MIT
# A sharp closed shell of a block with a boss past one side and 0.00001
# inside another, the block's top a neck that narrow between them: the
# boss's foot at the neck is concave like the rest of it, so the boss is
# left solid and the block hollowed exactly (mitcad#4522).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_boss_by_neck.cpp)
add_test(NAME geometry.shell_boss_by_neck COMMAND test_geometry_loft_shell shell_boss_by_neck)
set_tests_properties(geometry.shell_boss_by_neck PROPERTIES TIMEOUT 300)
