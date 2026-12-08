# SPDX-License-Identifier: MIT
# Casework's Hinges and Drawer Slides (mitcad#2604, mitcad#3737): a
# cabinet's four hinges and a drawer's pair of slides placed from the
# test's own component library by their mount frames. The Linux test's
# shared input script (tools/ui-casework-hardware-test.sh,
# tools/ui-scripts/casework-hardware.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1, which makes the library with mitcad-cli
# and fetches it from a local git repository.
add_test(NAME app.ui-windows-casework-hardware
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name casework-hardware
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-casework-hardware"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-casework-hardware PROPERTIES TIMEOUT 600)
