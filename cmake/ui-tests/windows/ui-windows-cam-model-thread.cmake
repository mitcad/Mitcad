# SPDX-License-Identifier: MIT
# Turn Threading from the thread the model has on the picked face
# (mitcad#7221): the size, hand and length filled, a size of the user's kept
# with a warning whose button takes the model's. The Linux test's shared
# input script (tools/ui-cam-model-thread-test.sh).
add_test(NAME app.ui-windows-cam-model-thread
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cam-model-thread-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cam-model-thread"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cam-model-thread PROPERTIES TIMEOUT 300)
