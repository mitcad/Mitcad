# SPDX-License-Identifier: MIT
# Texts, multileaders and text styles of 2D drafting (mitcad#4744): Text,
# Text Style, Multiline Text and Multileader in the in-place editor, and
# Edit Text by a double-click.
add_test(NAME app.ui-windows-drafting-text
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-text-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-text"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-text PROPERTIES TIMEOUT 180)
