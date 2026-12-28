# SPDX-License-Identifier: MIT
# The Simulate workspace's vibration studies (mitcad#6852) in the Floating
# and the Docked layout: the panels, the largest stress, a picked point's
# curves with their peaks named by mode, the played shape, its fatigue and a
# random shaking; the Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-vibration
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-vibration-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-vibration"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-vibration PROPERTIES TIMEOUT 460)
