# SPDX-License-Identifier: MIT
# View > Rendered with the render worker (mitcad#51, mitcad#214, mitcad#216),
# and the end of the app with the render dialogs open (mitcad#226).
add_test(NAME app.ui-windows-rendered-view
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-rendered-view-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-rendered-view"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-rendered-view PROPERTIES TIMEOUT 300)
