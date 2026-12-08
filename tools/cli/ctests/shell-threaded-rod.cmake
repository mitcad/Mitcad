# SPDX-License-Identifier: MIT
# Shell of a rod whose last change is a modelled M1x0.25 thread (mitcad#3703):
# the rod before the thread hollowed and the thread cut again into it. On a
# 2 mm rod the void is the rod's own offset and the thread removes what it
# removed from the solid rod; a wall thinner than the thread's depth follows
# the thread (mitcad#3733: the void the exact offset of the threaded rod), a
# rounded one is refused in words; a 40 mm rod of 160 turns (about 640
# faces) builds within the time limit with either wall, which the kernel's
# offset of the threaded rod does not come near (tests/shell_threaded_rod.json).
add_test(NAME cli.shell_threaded_rod
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_threaded_rod.json")
set_tests_properties(cli.shell_threaded_rod PROPERTIES TIMEOUT 120)
