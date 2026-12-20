# SPDX-License-Identifier: MIT
# The 2D drafting Model tab and drafting view (mitcad#4737): a model space
# of 100 000 lines shown whole, zoomed and panned with each frame under the
# test's limit, Zoom and Line typed in the model space, an edit asking for
# one tile.
add_test(NAME app.ui-windows-drafting-model-tab
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-model-tab-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-model-tab"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-model-tab PROPERTIES TIMEOUT 300)
