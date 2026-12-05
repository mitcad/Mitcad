# SPDX-License-Identifier: MIT
# Another program's six axes for the 3D mouse's navigation (live MCP's
# ui_navigate, mitcad#3226): the rates, the settings and the locks, the stop
# at zero axes and after the timeout, the device taking over and its reach
# kept. The controller's sources come with space_mouse.cmake.
target_sources(test_app PRIVATE tests/space_mouse_navigate.cpp)
