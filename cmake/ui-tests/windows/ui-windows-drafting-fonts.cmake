# SPDX-License-Identifier: MIT
# Shape fonts and their substitution (mitcad#4903): a drawing whose text
# styles name shape fonts, a font folder and a font map; the fonts
# substituted or not found reported once in one warning, whose row in the
# message history opens Font Substitutions.
add_test(NAME app.ui-windows-drafting-fonts
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-fonts-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-fonts"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-fonts PROPERTIES TIMEOUT 180)
