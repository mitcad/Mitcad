# SPDX-License-Identifier: MIT
# The threaded holes CAM finds in bodies scaled after their threads, on the
# geometry kernel (mitcad#7248; cam-scaled-thread-holes-test.py): one scaled
# evenly, two more along the holes' axes than across them, of which one keeps
# its cylinders and one has spline walls (mitcad#7423).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_scaled_thread_holes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-scaled-thread-holes-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-scaled-thread-holes")
  set_tests_properties(cli.cam_scaled_thread_holes PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
