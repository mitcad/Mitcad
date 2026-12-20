# SPDX-License-Identifier: MIT
# A graphics driver reset the 3D view cannot recover from (mitcad#5587):
# MITCAD_TEST_GL_RESET=lost-<n> makes OCCT's context one that cannot be made
# current; the recovery copy is written at once, the message comes once,
# the view never touches its context again, MitCad answers, Save and Save
# As work, a clean exit without a crash report; the Linux test's shared
# input script.
add_test(NAME app.ui-windows-gl-reset-lost
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-gl-reset-lost-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-gl-reset-lost"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-gl-reset-lost PROPERTIES TIMEOUT 600)
