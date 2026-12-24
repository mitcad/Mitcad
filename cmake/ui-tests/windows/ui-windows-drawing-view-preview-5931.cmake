# SPDX-License-Identifier: MIT
# Previews of views being placed (mitcad#5931): Base View at 1:2 shown at
# the pointer and placed from the cache, the projected view beside it
# worked out in a job, a detail at 5:1 shown where it goes, Esc.
add_test(NAME app.ui-windows-drawing-view-preview-5931
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-view-preview-5931-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-view-preview-5931"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-view-preview-5931 PROPERTIES TIMEOUT 420)
