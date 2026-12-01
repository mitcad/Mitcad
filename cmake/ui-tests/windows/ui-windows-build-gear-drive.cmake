# SPDX-License-Identifier: MIT
# Gear Drive (mitcad#2608): a planetary set, a gear train, a rack and pinion
# and a bevel pair each placed on a shaft's axis, refused in words where
# they cannot be made and made in one undo step; the planetary set opened
# again from its sun. The Linux test's shared input scripts
# (tools/ui-build-gear-drive-test.sh).
add_test(NAME app.ui-windows-build-gear-drive
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-gear-drive-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-gear-drive"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-gear-drive PROPERTIES TIMEOUT 1500)
