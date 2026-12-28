# SPDX-License-Identifier: MIT
# The CAM in the design's services (mitcad#7223): the shared steps of
# tools/ui-cam-design-services-test.sh in the Qt frontend, a changed feed's
# versions compared, Dependencies… from the sketch to the operation, a
# comment on the operation.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cam-design-services
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cam-design-services-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cam-design-services")
  set_tests_properties(app.ui-macos-cam-design-services PROPERTIES
    TIMEOUT 150 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
