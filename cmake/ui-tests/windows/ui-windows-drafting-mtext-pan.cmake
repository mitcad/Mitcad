# SPDX-License-Identifier: MIT
# A long multiline text panned in the 2D drafting Model tab (mitcad#5321):
# a text of 1 000 paragraphs panned down past the window each view holds,
# each frame and view under the test's limit, the text not laid out again.
add_test(NAME app.ui-windows-drafting-mtext-pan
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-mtext-pan-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-mtext-pan"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-mtext-pan PROPERTIES TIMEOUT 300)
