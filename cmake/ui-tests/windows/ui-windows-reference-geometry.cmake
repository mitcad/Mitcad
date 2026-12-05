# SPDX-License-Identifier: MIT
# Reference Geometry and Reference Edges (mitcad#3444, follow-up of
# mitcad#3200), Floating and Docked: picks in two components' occurrences,
# the timeline's Detach from Source and Link to Source with undo and redo,
# the edit panel of a detached reference, a link to a deleted source
# refused in words. The Linux test's shared input script
# (tools/ui-reference-geometry-test.sh).
add_test(NAME app.ui-windows-reference-geometry
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-reference-geometry-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-reference-geometry"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-reference-geometry PROPERTIES TIMEOUT 900)
