# SPDX-License-Identifier: MIT
# Preserve parametric history with the real kernel (mitcad#7372,
# preserve-history-test.py), on the synthetic design of
# cli.f3d_deviation_files: a rounding too large to build, the rounding that
# depends on it, a body of its own and an item nothing is decoded of all
# stay in the timeline without a stored body, also saved and opened again;
# repaired one after the other they build, and an earlier dimension reaches
# the last one.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.preserve_history
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/preserve-history-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --design "${CMAKE_CURRENT_BINARY_DIR}/exchange/deviation/Rounding.f3d"
            --dump "${CMAKE_CURRENT_BINARY_DIR}/exchange/deviation/Rounding.dump.json"
            --work "${CMAKE_CURRENT_BINARY_DIR}/preserve-history")
  set_tests_properties(cli.preserve_history PROPERTIES
    FIXTURES_REQUIRED cli_f3d_deviation TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
