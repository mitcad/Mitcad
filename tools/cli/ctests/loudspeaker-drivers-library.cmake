# SPDX-License-Identifier: MIT
# MitCad's typical loudspeaker drivers (mitcad#7998): the scripts of
# tools/libraries/loudspeaker-drivers built into a library, each driver's size
# and data, and boxes made with them (loudspeaker-drivers-library-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(BUILD_TESTING AND Python3_Interpreter_FOUND)
  add_test(NAME cli.loudspeaker_drivers_library
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/loudspeaker-drivers-library-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
            --work "${CMAKE_CURRENT_BINARY_DIR}/loudspeaker-drivers-library")
  set_tests_properties(cli.loudspeaker_drivers_library PROPERTIES TIMEOUT 200
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
