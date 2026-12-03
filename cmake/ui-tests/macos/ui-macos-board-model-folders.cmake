# SPDX-License-Identifier: MIT
# Settings › Assembly's Circuit boards' 3D model folders (mitcad#3110,
# mitcad#3151): the shared steps of tools/ui-board-model-folders-test.sh in
# the Qt frontend, a row added, kept, removed, and Insert Board finding a
# synthetic board's model through it.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-board-model-folders
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-board-model-folders-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-board-model-folders")
  set_tests_properties(app.ui-macos-board-model-folders PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
