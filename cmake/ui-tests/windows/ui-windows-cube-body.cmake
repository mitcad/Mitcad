# SPDX-License-Identifier: MIT
# A body of the open design as the orientation cube (mitcad#5825,
# mitcad#5886): the shared steps of tools/ui-cube-body-test.sh in the
# Floating and the Docked layout (orthographic and perspective, 150 % and
# 75 %, a body of a turned component, another design's window showing it
# too, mitcad#6379).
add_test(NAME app.ui-windows-cube-body
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cube-body-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cube-body"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cube-body PROPERTIES TIMEOUT 900)
