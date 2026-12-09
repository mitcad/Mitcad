# SPDX-License-Identifier: MIT
# Fillet and Chamfer on the edges of two bodies in one command (mitcad#3829):
# one OK adds a feature to each body as one undo step, a failure on the
# second body names it, Cancel adds nothing, an edit takes its own body
# only, save and reopen keep each feature. The Linux test's shared input
# script (tools/ui-fillet-chamfer-bodies-test.sh).
add_test(NAME app.ui-windows-fillet-chamfer-bodies
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-fillet-chamfer-bodies-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-fillet-chamfer-bodies"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-fillet-chamfer-bodies PROPERTIES TIMEOUT 420)
