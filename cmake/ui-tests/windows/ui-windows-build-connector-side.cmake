# SPDX-License-Identifier: MIT
# A connector's side and slot (mitcad#3654): the bracket by default on the
# first slot with its wall towards the side's middle, Flip and the F key
# over the view put it on the other edge and back, Tab steps Slot, Each
# Slot connects one on each slot. The Linux test's shared input script
# (tools/ui-build-connector-side-test.sh).
add_test(NAME app.ui-windows-build-connector-side
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-connector-side-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-connector-side"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-connector-side PROPERTIES TIMEOUT 300)
