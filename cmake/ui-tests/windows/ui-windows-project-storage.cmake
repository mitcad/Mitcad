# SPDX-License-Identifier: MIT
# A project's Storage as one control (mitcad#2628): the shared steps of
# tools/ui-project-storage-test.sh against mitcad-cli's stand-in service:
# Local and Git while MitCad Cloud is off, MitCad Cloud too once it is on, in
# New Project and Project Settings, and the storage change Local -> MitCad
# Cloud asking for the move.
add_test(NAME app.ui-windows-project-storage
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-project-storage-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-project-storage"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-project-storage PROPERTIES TIMEOUT 360)
