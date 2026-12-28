# SPDX-License-Identifier: MIT
# Make Hole Operations of holes whose modelled thread left no piece of their
# drilled wall, on the geometry kernel (mitcad#7234;
# cam-modelled-thread-holes-test.py): two M6 holes with a radial clearance and
# a 1/2-14 NPT one through a plate; the plan added as it is and generated.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_modelled_thread_holes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-modelled-thread-holes-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-modelled-thread-holes")
  set_tests_properties(cli.cam_modelled_thread_holes PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
