# SPDX-License-Identifier: MIT
# Tab and Shift+Tab in the 3D View's value editor follow the panel's own
# order (mitcad#5623, mitcad#5662): Points from Coordinates filled from the
# keyboard, the Linux test's shared input script
# (tools/ui-value-editor-tab-test.sh), in the Floating and the Docked
# layout.
add_test(NAME app.ui-windows-value-editor-tab
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-value-editor-tab-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-value-editor-tab"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-value-editor-tab PROPERTIES TIMEOUT 660)
