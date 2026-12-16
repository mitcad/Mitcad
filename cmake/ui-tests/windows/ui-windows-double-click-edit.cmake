# SPDX-License-Identifier: MIT
# A double-click in the 3D view edits the feature that made the item
# (mitcad#4143): the box's top face opens Extrude's edit panel, the
# fillet's face Fillet's, Esc closes each with the model unchanged, a
# single click only selects, a Flex item keeps its own session;
# Shift+double-click opens the feature's sketch (mitcad#5089). The Linux
# test's shared input script (tools/ui-double-click-edit-test.sh).
add_test(NAME app.ui-windows-double-click-edit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-double-click-edit-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-double-click-edit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-double-click-edit PROPERTIES TIMEOUT 400)
