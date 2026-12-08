# SPDX-License-Identifier: MIT
# Linked component editing started from the Browser and the linked-source
# notice (mitcad#3617): the linked row's disabled radio button, its menu's
# Edit in Place then Open Linked Design, Finish Edit in Place in the
# toolbar, the notice's Edit in Place beside Open Linked Design, the row's
# Edit in Place button and the Assembly double-click with the preference on.
# The Linux test is tools/ui-linked-edit-entry-test.sh.
add_test(NAME app.ui-windows-linked-edit-entry
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-linked-edit-entry-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-linked-edit-entry" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-linked-edit-entry PROPERTIES TIMEOUT 420)
