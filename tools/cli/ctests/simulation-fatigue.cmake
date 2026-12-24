# SPDX-License-Identifier: MIT
# Fatigue studies (mitcad#6150) on the real kernel: a bar in tension whose
# life, damage and safety factor are worked out by hand for each mean stress
# line, load cycles added up, a load history, the refusals in words, and a
# plate with a hole that cracks first at the hole's edge
# (tests/simulation_fatigue.json).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_fatigue
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_fatigue.json")
endif()
