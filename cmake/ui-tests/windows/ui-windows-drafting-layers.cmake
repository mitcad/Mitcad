# SPDX-License-Identifier: MIT
# The 2D drafting layers and the Properties palette (mitcad#4743): the
# sheet panel's New Layer, a model space viewport's VP Freeze in that
# viewport only, and a sheet line's Layer and Line Type changed in the
# Properties palette, each one undo step.
add_test(NAME app.ui-windows-drafting-layers
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-layers-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-layers"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-layers PROPERTIES TIMEOUT 180)
