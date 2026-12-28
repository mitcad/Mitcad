# SPDX-License-Identifier: MIT
# Place Component's Mount Frame on Automatic takes the end that fits
# (mitcad#7310): a synthetic fitting from a library (git) goes by its
# threaded end into a tapped collar and by its press end onto a pipe. The
# Linux test's shared input script (tools/ui-mount-frame-choice-test.sh).
add_test(NAME app.ui-windows-mount-frame-choice
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-mount-frame-choice-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-mount-frame-choice"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-mount-frame-choice PROPERTIES TIMEOUT 300)
