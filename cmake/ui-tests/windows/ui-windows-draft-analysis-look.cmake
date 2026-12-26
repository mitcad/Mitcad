# SPDX-License-Identifier: MIT
# Draft Analysis' refinement and look (mitcad#6673): the presets, a custom
# and a refused refinement, kept, edited and saved; the classes in their
# legend's colors, shaded, with the bodies' own edges over them in the visual
# styles, on a dark and a light background, Docked and Floating.
# The Linux test's shared input scripts (tools/ui-draft-analysis-look-test.sh).
add_test(NAME app.ui-windows-draft-analysis-look
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-draft-analysis-look-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-draft-analysis-look"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-draft-analysis-look PROPERTIES TIMEOUT 360)
