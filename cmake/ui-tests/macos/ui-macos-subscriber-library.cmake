# SPDX-License-Identifier: MIT
# MitCad's Pro and Enterprise libraries in Insert from Library (mitcad#6093,
# mitcad#7159): the shared steps of tools/ui-subscriber-library-test.sh in
# the Qt frontend against mitcad-cli's stand-in service: the check box takes
# a Pro library on this computer out of the list and brings it back without
# a download, its component in the design gets another size meanwhile, and
# MitCad Cloud's switch off lists it as any other.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-subscriber-library
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-subscriber-library-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-subscriber-library")
  set_tests_properties(app.ui-macos-subscriber-library PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
