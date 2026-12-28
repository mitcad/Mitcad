# SPDX-License-Identifier: MIT
# Annotation scaling of 2D drafting (mitcad#4901): the shared steps of
# tools/ui-drafting-annotation-scaling-test.sh in the Qt frontend: an
# annotative text on a sheet with viewports at 1:50 and 1:5, and Annotation
# Scale typed in the model space, which draws the text at its new height.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-annotation-scaling
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-annotation-scaling-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-annotation-scaling")
  set_tests_properties(app.ui-macos-drafting-annotation-scaling PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
