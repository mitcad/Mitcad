# SPDX-License-Identifier: MIT
# 2D drafting external references clipped, opened and edited in place
# (mitcad#5215): a design saved beside site.dxf and a read-only copy;
# site clipped and inverted, Edit Reference refused on the read-only one,
# a line saved into site.dxf with Edit Reference and Close Reference, Open
# Reference opening site.dxf in a tab of its own; all typed at the command
# line on the Model tab.
add_test(NAME app.ui-windows-drafting-xref-clip-edit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-xref-clip-edit-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-xref-clip-edit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-xref-clip-edit PROPERTIES TIMEOUT 240)
