# SPDX-License-Identifier: MIT
# The threaded holes CAM finds on a body that theirs was joined to after the
# thread, on the geometry kernel (mitcad#7251; cam-joined-thread-holes-test.py):
# moved before the join and scaled after it, through both bodies, and filled at
# the end by the other body.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_joined_thread_holes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-joined-thread-holes-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-joined-thread-holes")
  set_tests_properties(cli.cam_joined_thread_holes PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
