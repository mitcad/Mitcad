# SPDX-License-Identifier: MIT
# The document tabs while a design is lent to Edit in Place (mitcad#3411,
# mitcad#3462): the lent part's tab, the holder's tab, Show holder.mitcad
# and both tabs' × with Continue Editing, Floating and Docked at two window
# sizes, then in windows of their own. The shared steps of
# tools/ui-edit-in-place-tabs-test.sh.
add_test(NAME app.ui-windows-edit-in-place-tabs
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-edit-in-place-tabs-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-edit-in-place-tabs" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-edit-in-place-tabs PROPERTIES TIMEOUT 1200)
