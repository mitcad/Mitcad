# SPDX-License-Identifier: MIT
# Split Body of two open surface bodies by one plane with the real kernel
# (mitcad#8127, GitHub mitcad/Mitcad#2146, split-surface-bodies-test.py): four
# pieces listed, two of them kept, undone, saved, opened again and the plane
# moved; every piece kept; a plane that misses one of the bodies.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.split_surface_bodies
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/split-surface-bodies-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/split-surface-bodies")
  set_tests_properties(cli.split_surface_bodies PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
