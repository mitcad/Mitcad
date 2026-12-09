# SPDX-License-Identifier: MIT
# Two reported storage bins (mitcad#3767; f3d-reported-storage-bins-test.py):
# no item falls back or comes in partial (the pocket sketch's negative
# horizontal and vertical distances signed), and the height, floor, cell
# size and grid count changes rebuild without a failed feature, the label
# tag following the bin's width (skipped without the designs).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_storage_bins
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-storage-bins-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-storage-bins")
  set_tests_properties(cli.f3d_reported_storage_bins PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported storage bins: skipped")
endif()
