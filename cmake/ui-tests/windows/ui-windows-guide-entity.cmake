# SPDX-License-Identifier: MIT
# A tutorial's guide step on an exact entity of the design (mitcad#3254):
# the rectangle's right side outlined through a zoom and turns, its other
# sides mismatches, a missing entity reported. The Linux test's shared
# input script (tools/ui-guide-entity-test.sh).
add_test(NAME app.ui-windows-guide-entity
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-guide-entity-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-guide-entity"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-guide-entity PROPERTIES TIMEOUT 240)
