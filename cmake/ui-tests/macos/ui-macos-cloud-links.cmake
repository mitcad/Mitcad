# SPDX-License-Identifier: MIT
# MitCad links (mitcad#2403): the shared steps of tools/ui-cloud-links-test.sh
# against mitcad-cli's stand-in service: a fresh MitCad's link cancelled,
# then opened; a later start's link handed to the running MitCad; a hostile
# link refused; links off and MitCad Cloud off.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cloud-links
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cloud-links-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cloud-links")
  set_tests_properties(app.ui-macos-cloud-links PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
