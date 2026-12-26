# SPDX-License-Identifier: MIT
# Cooling studies (mitcad#6431): a small heat sink with three upright fins on
# the real kernel in still air, solved on the CPU, its temperatures, its field
# and streamlines; its heat transfer coefficients in a thermal study, which then
# comes to the same temperature; a case with a fan and a vent on its faces
# estimated, and what is refused (tests/simulation_cooling.json). --timings
# prints each step's time: nearly all of the test is the one solve.
if(BUILD_TESTING)
  add_test(NAME cli.simulation_cooling
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_cooling.json" --timings)
endif()
