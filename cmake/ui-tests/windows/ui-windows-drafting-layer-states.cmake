# SPDX-License-Identifier: MIT
# Layer merge, delete and layer states of 2D drafting (mitcad#5224): the
# sheet panel's Merge Layers… and Delete Layer (a used layer's entities
# moved to layer 0), a layer state saved and restored on the drafting
# command line, each one undo step.
add_test(NAME app.ui-windows-drafting-layer-states
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-layer-states-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-layer-states"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-layer-states PROPERTIES TIMEOUT 240)
