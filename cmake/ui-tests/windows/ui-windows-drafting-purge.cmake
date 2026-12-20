# SPDX-License-Identifier: MIT
# Purge, Audit and Overkill of 2D drafting (mitcad#4757): an unused layer
# purged as one undo step, the drawing audited without a change, two
# overlapping lines on Drawing1's sheet combined, each with its report.
add_test(NAME app.ui-windows-drafting-purge
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-purge-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-purge"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-purge PROPERTIES TIMEOUT 180)
