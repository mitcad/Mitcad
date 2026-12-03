# SPDX-License-Identifier: MIT
# Making a project keeps the open design (mitcad#2461): a loose design open,
# New Project opens the project in a new tab and the design's tab stays. The
# Linux test's shared driver script (tools/ui-project-keeps-design-test.sh).
add_test(NAME app.ui-windows-project-keeps-design
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-project-keeps-design-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-project-keeps-design"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-project-keeps-design PROPERTIES TIMEOUT 300)
