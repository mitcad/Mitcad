# SPDX-License-Identifier: MIT
# Tube (mitcad#5761) on Mesa's software renderer: a tube from the Create
# group placed on XY and edited, its volumes, faces and the refusal of a
# bad Inner Diameter checked; the shared steps of
# tools/ui-primitive-tube-test.sh.
add_test(NAME app.ui-windows-primitive-tube
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-primitive-tube-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-primitive-tube"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-primitive-tube PROPERTIES TIMEOUT 180)
