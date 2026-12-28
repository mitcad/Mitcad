# SPDX-License-Identifier: MIT
# A model space view's drafting edited on the Model tab (mitcad#5814): a
# double-click inside an entered view and its panel's Edit on the Model Tab;
# the panel's Display Locked note (mitcad#5826).
add_test(NAME app.ui-windows-drafting-viewport-model-tab-5814
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-viewport-model-tab-5814-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-viewport-model-tab-5814"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-viewport-model-tab-5814 PROPERTIES TIMEOUT 420)
