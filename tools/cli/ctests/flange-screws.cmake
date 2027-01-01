# SPDX-License-Identifier: MIT
# The parts library's flange screws, smooth and serrated, in Mount Component
# (mitcad#8143, flange-screws-test.py): the row by the hole, the flange on the
# component, the serrations of the underside, the parts list, in the design
# saved and opened again. Needs git (the library is made and fetched in the
# test's folder).
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.flange_screws
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/flange-screws-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --generator "${PROJECT_SOURCE_DIR}/tools/libraries/make-fastener-library.py"
            --work "${CMAKE_CURRENT_BINARY_DIR}/flange-screws")
  set_tests_properties(cli.flange_screws PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
