# SPDX-License-Identifier: MIT
# A graphics driver reset while a design is open (mitcad#3319): the 3D
# view, told of a reset by MITCAD_TEST_GL_RESET, is rebuilt and draws the
# same picture, twice; the selection and the undo history stay, the status
# line says it, the design saves, a clean exit without a crash report; the
# Linux test's shared input script.
add_test(NAME app.ui-windows-gl-reset
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-gl-reset-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-gl-reset"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-gl-reset PROPERTIES TIMEOUT 600)
