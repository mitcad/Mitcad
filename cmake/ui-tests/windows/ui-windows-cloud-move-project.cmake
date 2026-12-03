# SPDX-License-Identifier: MIT
# Move Project to MitCad Cloud... (mitcad#2467, mitcad#2486): the shared
# steps of tools/ui-cloud-move-project-test.sh against mitcad-cli's
# stand-in service: a project's design listed on the Start page's add card
# and uploaded with tags, its other files kept on this computer, and the
# band saying where the project went.
add_test(NAME app.ui-windows-cloud-move-project
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cloud-move-project-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cloud-move-project"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cloud-move-project PROPERTIES TIMEOUT 360)
