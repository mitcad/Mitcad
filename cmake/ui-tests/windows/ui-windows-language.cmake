# SPDX-License-Identifier: MIT
# Check English startup and preference precedence, then the ribbon, command
# search and model messages in the registered languages. The pseudo-language
# checks for clipped captions.
add_test(NAME app.ui-windows-language
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-language-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-language"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
# Nine languages since German and French (mitcad#2653, mitcad#2651), ten
# since Polish (mitcad#3005).
set_tests_properties(app.ui-windows-language PROPERTIES TIMEOUT 1700)
