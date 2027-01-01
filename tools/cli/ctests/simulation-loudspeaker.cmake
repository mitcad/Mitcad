# SPDX-License-Identifier: MIT
# Loudspeaker studies (mitcad#7998) on the real kernel, their boxes drawn by
# loudspeaker_design.py: a closed and a vented box, a passive radiator, the
# tuning put into the port's parameter and a leak
# (simulation-loudspeaker-test.py); the air and the walls of a box without and
# with a brace and of one with two chambers (…-walls-test.py); the sound around a small box to 5 kHz by both
# methods, stopped and continued (…-radiation-test.py); a two-way box with its
# crossover, its fit, its parts and its files (…-crossover-test.py). The long
# one goes to 20 kHz and compares published boxes with what was measured of
# them.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(BUILD_TESTING AND Python3_Interpreter_FOUND)
  foreach(part "" -walls -radiation -crossover)
    string(REPLACE "-" "_" name "simulation_loudspeaker${part}")
    add_test(NAME cli.${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-loudspeaker${part}-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-loudspeaker${part}")
    set_tests_properties(cli.${name} PROPERTIES TIMEOUT 100
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endforeach()
  # Three boxes with their walls' modes, two of them with the sound around them.
  set_tests_properties(cli.simulation_loudspeaker_walls PROPERTIES TIMEOUT 200)
  # Five solves of the sound around a box, two of them to 5 kHz: such a one took
  # 30 s on the machine that checks the branches.
  set_tests_properties(cli.simulation_loudspeaker_radiation PROPERTIES TIMEOUT 200)
  add_test(NAME cli.simulation_loudspeaker_long
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/simulation-loudspeaker-radiation-test.py"
            --long --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/simulation-loudspeaker-long")
  # The sound around five boxes, held to measurements and to no time,
  # so it runs beside other tests. The solver takes every core it is given and
  # kept 10 of them busy over the whole test (904 s of processor time in 91 s,
  # 30.12.2026): PROCESSORS books them where the test runner has no history.
  set_tests_properties(cli.simulation_loudspeaker_long PROPERTIES TIMEOUT 3600 PROCESSORS 10
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
