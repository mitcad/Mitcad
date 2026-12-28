# SPDX-License-Identifier: MIT
# The component selected in Insert from Library, read by itself after the
# tiles (mitcad#7269): a group opened, two groups one right after the other,
# a component inserted right after it is selected, the window closed at
# once, on a library of 48 components made by the test. The Linux test is
# tools/ui-library-select-test.sh, with the same driver script. Needs Python
# for the library and the check of the log.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME app.ui-windows-library-select
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-library-select-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>" -Python "${Python3_EXECUTABLE}"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-library-select"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-library-select PROPERTIES TIMEOUT 300)
endif()
