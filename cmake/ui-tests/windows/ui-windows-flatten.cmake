# SPDX-License-Identifier: MIT
# Flatten (mitcad#6260): a whole cone laid flat through a place on its base
# edge, saved, opened again and edited. The Linux test's shared input scripts
# (tools/ui-flatten-test.sh).
add_test(NAME app.ui-windows-flatten
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-flatten-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-flatten"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-flatten PROPERTIES TIMEOUT 420)
