# SPDX-License-Identifier: MIT
# 2D drafting images and PDF underlays (mitcad#5219): a design saved beside
# site.png and plan.pdf; the image and the page attached, clipped and faded
# at the command line, shown through the sheet's viewport and plotted.
add_test(NAME app.ui-windows-drafting-images
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-images-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-images"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-images PROPERTIES TIMEOUT 240)
