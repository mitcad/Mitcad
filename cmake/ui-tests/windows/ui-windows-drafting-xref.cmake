# SPDX-License-Identifier: MIT
# 2D drafting external references (mitcad#4755): a design saved beside a
# second drawing site.dxf; the drawing attached with XATTACH, reloaded and
# bound with XREF, all typed at the command line on the Model tab.
add_test(NAME app.ui-windows-drafting-xref
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-xref-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-xref"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-xref PROPERTIES TIMEOUT 180)
