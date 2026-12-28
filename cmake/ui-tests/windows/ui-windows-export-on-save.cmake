# SPDX-License-Identifier: MIT
# Export on Save (mitcad#7241): turned on in the Browser, which saves write
# their files, another folder, a write-protected one and its message, light;
# exports that take long and Exit with Skip, dark; the Linux test's shared
# input scripts.
add_test(NAME app.ui-windows-export-on-save
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-export-on-save-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-export-on-save"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-export-on-save PROPERTIES TIMEOUT 360)
