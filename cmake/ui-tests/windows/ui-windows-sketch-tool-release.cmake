# SPDX-License-Identifier: MIT
# The button's release and Esc while a sketch tool's own job computes
# (mitcad#6161): each takes effect once the job has ended, and a release
# behind the progress dialog ends the tool too. The Linux test's shared
# input script (tools/ui-sketch-tool-release-test.sh).
add_test(NAME app.ui-windows-sketch-tool-release
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-tool-release-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-tool-release"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-tool-release PROPERTIES TIMEOUT 180)
