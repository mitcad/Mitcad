# SPDX-License-Identifier: MIT
# Place Component on the ground (mitcad#2868): in an empty design a
# synthetic configurable bin from a library (git) is previewed at the
# origin before a pick, its card's options form shows every value whole,
# and a click where there is no geometry places it on the ground there.
# The Linux test's shared input script (tools/ui-place-on-ground-test.sh).
add_test(NAME app.ui-windows-place-on-ground
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-place-on-ground-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-place-on-ground"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-place-on-ground PROPERTIES TIMEOUT 300)
