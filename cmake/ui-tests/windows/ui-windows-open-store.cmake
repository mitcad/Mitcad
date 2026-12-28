# SPDX-License-Identifier: MIT
# Designs opened from the command line, drawn as computed and as taken from
# the store of computed results, and one whose fillet found its edges under
# their new names (mitcad#272).
add_test(NAME app.ui-windows-open-store
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-open-store-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-open-store"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-open-store PROPERTIES TIMEOUT 240)
