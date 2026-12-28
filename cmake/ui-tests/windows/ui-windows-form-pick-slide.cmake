# SPDX-License-Identifier: MIT
# Edit Form's boxes over the cage, loops and strips by double-clicks, Slide
# Edge and Tab for Display (mitcad#7440), Floating and Docked. The Linux
# test's shared input script (tools/ui-form-pick-slide-test.sh).
add_test(NAME app.ui-windows-form-pick-slide
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-form-pick-slide-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-form-pick-slide"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-form-pick-slide PROPERTIES TIMEOUT 660)
