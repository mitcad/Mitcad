# SPDX-License-Identifier: MIT
# The Quick Select and Image Adjust dialogs of 2D drafting (mitcad#5453):
# the shared steps of tools/ui-drafting-dialogs-test.sh in the Qt frontend:
# Quick Select from the Drafting tab, typed and from the panel, Image Adjust
# from the drawing area's menu, typed and from the Properties section, PDF
# Adjust's Monochrome.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-dialogs
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-dialogs-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-dialogs")
  set_tests_properties(app.ui-macos-drafting-dialogs PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
