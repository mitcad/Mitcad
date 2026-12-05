# SPDX-License-Identifier: MIT
# The web browser refused where Windows' version as Chromium reads it could
# not be read (mitcad#3346): Chromium's own check of the read would end
# MitCad there. With the version given as unread
# (MITCAD_TEST_WEB_WINDOWS_VERSION), the example tutorial and Component from
# Web are refused before CEF starts in words and log lines of their own (not
# an old Windows'), the files tried and where the run is (program, working
# folder, elevation) in the log, and the version read again at the second
# try; exit code 0. One run of the application, stopped after 300 s
# (ui-tutorials-test.py's RUN_TIMEOUT). Only where the web browser component
# is built.
find_package(Python3 COMPONENTS Interpreter QUIET)
get_property(tutorials_unread_web_browser GLOBAL PROPERTY MITCAD_BROWSER_COMPONENT_DIR)
if(Python3_Interpreter_FOUND AND tutorials_unread_web_browser)
  add_test(NAME app.ui-windows-tutorials-unread-windows
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" unread-windows
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-windows-tutorials-unread-windows"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${tutorials_unread_web_browser}"
            "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  set_tests_properties(app.ui-windows-tutorials-unread-windows PROPERTIES TIMEOUT 360
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
