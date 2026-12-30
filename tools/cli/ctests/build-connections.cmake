# SPDX-License-Identifier: MIT
# The parts library's connections on its real profiles (mitcad#7472,
# build-connections-test.py): the holes of each take the material worked out
# from the section, no part cuts another but a thread and a connector's
# teeth, and each screw is on the axis of its holes. On the designs of the
# generated library (the folder MITCAD_PROFILES_LIBRARY; skipped without
# it). Needs git (a library is made and fetched in the test's folder).
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.build_connections
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/build-connections-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
            --work "${CMAKE_CURRENT_BINARY_DIR}/build-connections")
  set_tests_properties(cli.build_connections PROPERTIES TIMEOUT 200
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "build connections: skipped")
endif()
