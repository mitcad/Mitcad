# SPDX-License-Identifier: MIT
# Editing comments and replies after they were written (mitcad#3549,
# mitcad#3738): images removed and attached, an annotated capture added,
# Cancel and an unchanged OK, an addressed comment edited, the viewer's
# Remove Image, kept in the saved file and edited again after it is opened;
# the Linux test's shared input scripts (tools/ui-comments-edit-test.sh).
add_test(NAME app.ui-windows-comments-edit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-comments-edit-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-comments-edit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-comments-edit PROPERTIES TIMEOUT 600)
