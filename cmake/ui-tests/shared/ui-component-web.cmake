# SPDX-License-Identifier: MIT
# Insert > Component from Web (mitcad#1579): a page of the test's own HTTP
# server with a STEP file, a zip of two and a PDF, through the real CEF
# window of the web browser component the build made, used from the build
# tree (MITCAD_BROWSER_COMPONENT_DIR: no download, no network beyond the
# test's own server); only where the component is built
# (app/webbrowser/CMakeLists.txt).
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser)
  set(web_ui_test "app.ui-${selection_ui_platform}-component-web")
  if(APPLE)
    add_test(NAME "${web_ui_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-component-web-test.sh"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-macos-component-web" "${selection_ui_web_browser}")
  else()
    selection_ui_command_prefix(400)
    add_test(NAME "${web_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-component-web-test.py"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-component-web"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  endif()
  set_tests_properties("${web_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${web_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
    # The two tests below at the pacing of app.ui-linux-component-web
    # (PACING in tools/ui-component-web-test.py): their steps wait for log
    # lines and files, not for the driver's 50 ms tick and 250 ms settle
    # (mitcad#7590).
    set(web_scale_pacing "MITCAD_TEST_STEP_MS=10;MITCAD_TEST_SETTLE_MS=50")
    # The same view on a display scaled by 1.65 (mitcad#1654): the page
    # fills it and a click at the button's place on the screen clicks it,
    # also after the screen is announced again at that scale; the frames of the view's
    # physical pixels (--device-scale, mitcad#1657: CEF given the view in
    # physical pixels, the page's zoom the scale); the screen read with xwd,
    # the clicks X input.
    selection_ui_command_prefix(410)
    add_test(NAME "app.ui-linux-component-web-scale"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-component-web-scale-test.py" --device-scale
              "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-linux-component-web-scale"
              "${selection_ui_web_browser}" "$<TARGET_FILE_DIR:Qt6::Core>")
    set_tests_properties("app.ui-linux-component-web-scale" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;LIBGL_ALWAYS_SOFTWARE=1;${web_scale_pacing}")
    # The same at an integer scale, 2 (mitcad#1716): with the window resized
    # in steps, every frame drawn at the scale it was painted with, at 1.65
    # above and at 2 here.
    selection_ui_command_prefix(420)
    add_test(NAME "app.ui-linux-component-web-scale-2"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-component-web-scale-test.py" --device-scale --scale 2
              "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-linux-component-web-scale-2"
              "${selection_ui_web_browser}" "$<TARGET_FILE_DIR:Qt6::Core>")
    set_tests_properties("app.ui-linux-component-web-scale-2" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;LIBGL_ALWAYS_SOFTWARE=1;${web_scale_pacing}")
  endif()
endif()
