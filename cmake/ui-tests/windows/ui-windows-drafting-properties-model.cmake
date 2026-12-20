# SPDX-License-Identifier: MIT
# The Properties of the Model tab's selection (mitcad#5217): a circle's
# Radius, a hatch's Scale and a block reference's attribute value typed, a
# mixed selection's Layer and a dynamic block reference's Visibility State
# chosen in the drawing panel.
add_test(NAME app.ui-windows-drafting-properties-model
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-properties-model-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-properties-model"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-properties-model PROPERTIES TIMEOUT 240)
