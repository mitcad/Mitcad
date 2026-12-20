# SPDX-License-Identifier: MIT
# 2D drafting images and PDF underlays (mitcad#5219): the shared steps of
# tools/ui-drafting-images-test.sh in the Qt frontend: an image and a PDF
# page attached, clipped and faded, shown through the sheet's viewport and
# plotted.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-images
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-images-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-images")
  set_tests_properties(app.ui-macos-drafting-images PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
