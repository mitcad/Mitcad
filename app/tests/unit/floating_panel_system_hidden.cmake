# SPDX-License-Identifier: MIT
# A floated panel whose window the system minimized (mitcad#4555): its View
# › Panels entry turned on brings it back, a panel shown again after the
# Start page or its design's tab is not minimized again, at its place, and
# the entry and the window agree. Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/floating_panel_system_hidden.cpp framework/FloatingPanelWindow.cpp
               framework/FloatingPanelWindow.hpp)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # The X11 owner and task bar state in framework/FloatingPanelWindow.cpp.
  target_link_libraries(test_app PRIVATE X11::xcb)
endif()
