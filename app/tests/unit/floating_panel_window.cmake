# SPDX-License-Identifier: MIT
# The Docked layout's floating Browser and Command panels as windows the
# system can tile and resize (mitcad#3259): the window flags, the drag out
# of the dock left to Qt, the main window's shortcuts lent while the panel's
# window is active; owned by the main window's window after each way it
# floats (mitcad#4326). Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/floating_panel_window.cpp framework/FloatingPanelWindow.cpp
               framework/FloatingPanelWindow.hpp)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # The X11 owner and task bar state in framework/FloatingPanelWindow.cpp.
  target_link_libraries(test_app PRIVATE X11::xcb)
endif()
