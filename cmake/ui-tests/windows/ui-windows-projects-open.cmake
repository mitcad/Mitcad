# SPDX-License-Identifier: MIT
# The Projects panel lists the open projects only (mitcad#2469): two projects
# open in two tabs, a loose design, the last design of a project closed. The
# Linux test's shared driver script (tools/ui-projects-open-test.sh).
add_test(NAME app.ui-windows-projects-open
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-projects-open-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-projects-open"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-projects-open PROPERTIES TIMEOUT 300)
