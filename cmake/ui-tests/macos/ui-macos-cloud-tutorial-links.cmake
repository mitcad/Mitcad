# SPDX-License-Identifier: MIT
# MitCad Cloud tutorial links (mitcad#2401): the shared steps of
# tools/ui-cloud-tutorial-links-test.sh against mitcad-cli's stand-in
# service, on the web browser component the build made: a fresh MitCad's
# lesson link cancelled, then a course's link opened (the course installed,
# its lesson started under the strict policy); a later start's lesson link
# handed to the running MitCad; links off and MitCad Cloud off; a hidden
# course refused and removed by Update. Only where the component is built.
get_property(cloud_tutorial_links_web_browser GLOBAL PROPERTY MITCAD_BROWSER_COMPONENT_DIR)
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE
   AND cloud_tutorial_links_web_browser)
  add_test(NAME app.ui-macos-cloud-tutorial-links
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cloud-tutorial-links-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cloud-tutorial-links"
            "${cloud_tutorial_links_web_browser}")
  set_tests_properties(app.ui-macos-cloud-tutorial-links PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
