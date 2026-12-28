# SPDX-License-Identifier: MIT
# A custom thread with diameters of its own at a pitch its calculated
# profile has no core for (mitcad#7288): one turn over a cylinder, the same
# solid whatever the basic size's major diameter, listed by the threads
# query with both, and a shell under it (tests/explicit_profile_thread_7288.json).
add_test(NAME cli.explicit_profile_thread_7288
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/explicit_profile_thread_7288.json")
set_tests_properties(cli.explicit_profile_thread_7288 PROPERTIES TIMEOUT 100)
