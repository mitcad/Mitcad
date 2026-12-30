# SPDX-License-Identifier: MIT
# The parts library's butt hinge (mitcad#7928, butt-hinge-library-test.py):
# made by its generator, its four sizes checked by values typed in the test
# (three steel bodies, the screw holes, the frames, the bill of materials),
# turned from 180 to 0 degrees without a touch, dragged, mounted by its first
# leaf; a design with the hinge as it was before, updated. Needs git (the
# library is made and fetched in the test's folder).
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.butt_hinge_library
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/butt-hinge-library-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
            --work "${CMAKE_CURRENT_BINARY_DIR}/butt-hinge-library")
  set_tests_properties(cli.butt_hinge_library PROPERTIES TIMEOUT 200
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
