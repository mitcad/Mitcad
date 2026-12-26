# SPDX-License-Identifier: MIT
# The parts library's ISO 4762 screw sized by the hole it is placed in
# (mitcad#6920, screw-size-by-hole-test.py): by the thread of a tapped hole,
# its pitch too, by a plain hole's diameter, by the thread behind a plain
# hole; no size for a hole too small; placed, its seat and its joint. Needs
# git (the library is made and fetched in the test's folder).
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.screw_size_by_hole
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/screw-size-by-hole-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --generator "${PROJECT_SOURCE_DIR}/tools/libraries/make-fastener-library.py"
            --work "${CMAKE_CURRENT_BINARY_DIR}/screw-size-by-hole")
  set_tests_properties(cli.screw_size_by_hole PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
