# SPDX-License-Identifier: MIT
# Live previews of the 2D drafting commands (mitcad#5542): the pointer moved
# during Line, Circle, Move and a Linear dimension on the Model tab, each
# preview (the rubber band, what is added, changed and removed) read from
# the drawing area's log.
add_test(NAME app.ui-windows-drafting-preview
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-preview-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-preview"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-preview PROPERTIES TIMEOUT 240)
