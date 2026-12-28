# SPDX-License-Identifier: MIT
# The CAM in the design's services (mitcad#7223): a changed feed's versions
# compared, Dependencies... from the sketch to the operation, a comment on
# the operation; the Linux test's shared input script.
add_test(NAME app.ui-windows-cam-design-services
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cam-design-services-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cam-design-services"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cam-design-services PROPERTIES TIMEOUT 150)
