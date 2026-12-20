# SPDX-License-Identifier: MIT
# A joint separated again (mitcad#5551): two lines joined with Coincident,
# the joint's Coincident symbol deleted and one line dragged away alone,
# then the same with Split at Point. The Linux test's shared input script
# (tools/ui-sketch-separate-joint-test.sh).
add_test(NAME app.ui-windows-sketch-separate-joint
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-separate-joint-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-separate-joint"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-separate-joint PROPERTIES TIMEOUT 300)
