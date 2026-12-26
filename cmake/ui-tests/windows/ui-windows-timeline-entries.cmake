# SPDX-License-Identifier: MIT
# When components were made and copied, in the Timeline (mitcad#6671): an
# entry for New Component, each Paste and Paste New, a feature made between
# two pastes, the saved design opened again. The Linux test's shared input
# scripts (tools/ui-timeline-entries-test.sh).
add_test(NAME app.ui-windows-timeline-entries
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-timeline-entries-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-timeline-entries"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-timeline-entries PROPERTIES TIMEOUT 400)
