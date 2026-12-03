# SPDX-License-Identifier: MIT
# MitCad Cloud tutorial links (mitcad#2401): the shared steps of
# tools/ui-cloud-tutorial-links-test.sh against mitcad-cli's stand-in
# service, on the web browser component the build made: a fresh MitCad's
# lesson link cancelled, then a course's link opened (the course installed,
# its lesson started under the strict policy); a later start's lesson link
# handed to the running MitCad; links off and MitCad Cloud off; a hidden
# course refused and removed by Update. Only where the component is built.
get_property(cloud_tutorial_links_web_browser GLOBAL PROPERTY MITCAD_BROWSER_COMPONENT_DIR)
if(cloud_tutorial_links_web_browser)
  add_test(NAME app.ui-windows-cloud-tutorial-links
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cloud-tutorial-links-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
            -WebBrowser "${cloud_tutorial_links_web_browser}"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-cloud-tutorial-links"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-cloud-tutorial-links PROPERTIES TIMEOUT 600)
endif()
