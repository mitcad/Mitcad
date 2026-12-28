# SPDX-License-Identifier: MIT
# A wing of several sections (mitcad#7196): the reference wing built in the
# Floating layout, a stored one edited in the Docked layout; the shared steps
# of tools/ui-wing-sections-test.sh.
add_test(NAME app.ui-windows-wing-sections
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wing-sections-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-wing-sections"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-wing-sections PROPERTIES TIMEOUT 100)
