# SPDX-License-Identifier: MIT
# The Symbol Library in a sketch (mitcad#6225), Floating and Docked:
# Export as Symbol into My Library and This Design, Add
# Symbol's card, the quick search by its key, a library's symbol replaced and
# the placed ones updated from the right-click menu, and the Symbol Library
# window (rename, group, copy, delete, one file out and in).
# The Linux test is tools/ui-symbols-sketch-test.sh.
add_test(NAME app.ui-windows-symbols-sketch
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-symbols-sketch-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-symbols-sketch" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-symbols-sketch PROPERTIES TIMEOUT 280)
