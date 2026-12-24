# SPDX-License-Identifier: MIT
# The Quick Select and Image Adjust dialogs of 2D drafting (mitcad#5453): a
# design saved beside site.png and plan.pdf; Quick Select from the Drafting
# tab, typed and from the panel, Image Adjust from the drawing area's menu,
# typed and from the Properties section, PDF Adjust's Monochrome.
add_test(NAME app.ui-windows-drafting-dialogs
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-dialogs-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-dialogs"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-dialogs PROPERTIES TIMEOUT 240)
