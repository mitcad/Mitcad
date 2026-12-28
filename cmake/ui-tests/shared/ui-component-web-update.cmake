# SPDX-License-Identifier: MIT
# The web browser component installed while MitCad is worked in (mitcad#6292,
# MitCad Cloud feedback report 2383): `update`, its background update
# installing while the part Component from Web inserted is moved by its
# arrow, the drag followed and nothing else changed; `install`, the first
# download and the one Tutorials starts for a component too old for them,
# their progress dialog shown while the package installs. A local HTTPS
# server serves a small package signed for the run (openssl, mitcad-release),
# which only a build with MITCAD_UPDATE_TEST_HOOKS reads. One run of the
# application and two, each stopped after 300 s. Linux and Windows; only
# where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND TARGET mitcad-release AND Python3_Interpreter_FOUND
   AND MITCAD_UPDATE_TEST_HOOKS AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(web_update_ui_display 521)
  foreach(web_update_ui_mode IN ITEMS update install)
    set(web_update_ui_test "app.ui-${selection_ui_platform}-component-web-${web_update_ui_mode}")
    selection_ui_command_prefix(${web_update_ui_display})
    math(EXPR web_update_ui_display "${web_update_ui_display} + 4")
    add_test(NAME "${web_update_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-component-web-update-test.py" ${web_update_ui_mode}
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "$<TARGET_FILE:mitcad-release>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-component-web-${web_update_ui_mode}"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
    set_tests_properties("${web_update_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    if(selection_ui_platform STREQUAL "linux")
      set_property(TEST "${web_update_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
    endif()
  endforeach()
endif()
