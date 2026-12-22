# SPDX-License-Identifier: MIT
# A model space view's Display Locked note in its panel (mitcad#5826): shown
# while its frame has Display Locked, gone when it is cleared.
add_test(NAME app.ui-windows-drafting-viewport-locked-5826
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-viewport-locked-5826-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-viewport-locked-5826"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-viewport-locked-5826 PROPERTIES TIMEOUT 300)
