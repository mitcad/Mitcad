# SPDX-License-Identifier: MIT
# Mount Component with a round mount face (mitcad#4605): a rod's round face
# hides the profile's rows, its ghost follows the pointer into a hole of a
# block that is no Build part, a click on the hole's wall picks it, Mount
# puts it in; the timeline's mount cell edits it and lists its joint.
add_test(NAME app.ui-windows-build-mount-shaft
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-mount-shaft-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-mount-shaft"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-mount-shaft PROPERTIES TIMEOUT 300)
