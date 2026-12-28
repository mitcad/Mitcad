# SPDX-License-Identifier: MIT
# The web browser refused on a Windows that Chromium reads as older than
# Windows 10 (mitcad#2802, GitHub mitcad/Mitcad#867): CEF's start would end
# MitCad with a fatal check there. With Windows' version given as Windows
# 8's (MITCAD_TEST_WEB_WINDOWS_VERSION), the example tutorial and Component
# from Web are refused in words before CEF starts, over a modified design
# that keeps its block and changes and is worked on after; exit code 0. One
# run of the application, stopped after 300 s (ui-tutorials-test.py's
# RUN_TIMEOUT). Windows only: the version is Windows'.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform STREQUAL "windows" AND selection_ui_web_browser)
  set(tutorials_old_windows_ui_test "app.ui-windows-tutorials-old-windows")
  add_test(NAME "${tutorials_old_windows_ui_test}"
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" old-windows
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-windows-tutorials-old-windows"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
            "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  set_tests_properties("${tutorials_old_windows_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
