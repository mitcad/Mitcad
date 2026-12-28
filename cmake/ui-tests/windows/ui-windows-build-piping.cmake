# SPDX-License-Identifier: MIT
# Piping (mitcad#7161): the group shown once a subscribers' library is on the
# computer, the choices narrowing, a line by clicked ends, a pipe to an end,
# a flange set with a weld seam, an edit and Undo. The Linux test's shared
# input script (tools/ui-build-piping-test.sh).
add_test(NAME app.ui-windows-build-piping
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-piping-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-piping"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-piping PROPERTIES TIMEOUT 360)
