# SPDX-License-Identifier: MIT
# A cut's preview marks red what the cut removes, and nothing in a
# component or a body left out of it (mitcad#6251), in the Docked layout.
# The Linux test is tools/ui-cut-preview-scope-test.sh.
add_test(NAME app.ui-windows-cut-preview-scope
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cut-preview-scope-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cut-preview-scope" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cut-preview-scope PROPERTIES TIMEOUT 420)
