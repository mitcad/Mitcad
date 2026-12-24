# SPDX-License-Identifier: MIT
# The Simulate workspace's fatigue studies (mitcad#6150) in the Floating
# and the Docked layout: the settings, the load cycles with a history from a
# file, the life on the bodies, the eye and results out of date; the Linux
# test's shared input script.
add_test(NAME app.ui-windows-simulate-fatigue
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-fatigue-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-fatigue"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-fatigue PROPERTIES TIMEOUT 460)
