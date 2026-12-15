# SPDX-License-Identifier: MIT
# Emboss onto several faces of one body, New Body and New Component
# (mitcad#4694): a rectangle projected across the two side faces of a rod
# and raised, both faces back in the edits from the timeline, New Body and
# New Component leaving the rod unchanged, in the Floating and the Docked
# layout. The Linux test's shared input script (tools/ui-emboss-faces-test.sh).
add_test(NAME app.ui-windows-emboss-faces
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-emboss-faces-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-emboss-faces"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-emboss-faces PROPERTIES TIMEOUT 600)
