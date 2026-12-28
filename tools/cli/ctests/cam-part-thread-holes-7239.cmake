# SPDX-License-Identifier: MIT
# Holes whose modelled thread runs along a part of their drilled wall, on the
# geometry kernel (mitcad#7239; cam-part-thread-holes-test.py): M6 threads 5
# long in holes 8 deep and a 1/2-14 NPT one in a plate thicker than its taper;
# the holes found, Make Hole Operations, a Thread Milling and a Helical Bore.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_part_thread_holes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-part-thread-holes-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-part-thread-holes")
  set_tests_properties(cli.cam_part_thread_holes PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
