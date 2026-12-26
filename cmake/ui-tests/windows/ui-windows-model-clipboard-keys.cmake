# SPDX-License-Identifier: MIT
# The Copy and Paste keys of components and bodies (mitcad#6585): from the
# view and the Browser, beside a rename editor's, an open sketch's and a
# read-only window's. The shared input script
# tools/ui-scripts/model-clipboard-keys.mitcad-ui, as on Linux.
add_test(NAME app.ui-windows-model-clipboard-keys
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-model-clipboard-keys-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-model-clipboard-keys"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-model-clipboard-keys PROPERTIES TIMEOUT 200)
