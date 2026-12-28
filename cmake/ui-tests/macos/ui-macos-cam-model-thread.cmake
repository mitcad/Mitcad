# SPDX-License-Identifier: MIT
# Turn Threading from the thread the model has on the picked face
# (mitcad#7221): the shared steps of tools/ui-cam-model-thread-test.sh in the
# Qt frontend, the size, hand and length filled, a size of the user's kept
# with a warning whose button takes the model's.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cam-model-thread
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cam-model-thread-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cam-model-thread")
  set_tests_properties(app.ui-macos-cam-model-thread PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
