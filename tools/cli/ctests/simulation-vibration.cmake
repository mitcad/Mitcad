# SPDX-License-Identifier: MIT
# Vibration studies (mitcad#6433) on the real kernel: a bracket's arm shaken
# at its base, driven by two forces and shaken at random, its natural
# frequency, its tip's movement and its stress within 2 % of beam theory and
# of Miles' equation; the fields, the stress given to a fatigue study and the
# refusals in words (tests/simulation_vibration.json).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_vibration
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_vibration.json")
endif()
