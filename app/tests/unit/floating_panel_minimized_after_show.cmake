# SPDX-License-Identifier: MIT
# A floated panel the system minimizes right after MitCad shows it
# (mitcad#4889): shown again, once per show; a panel minimized on its own
# comes back with the main window's restore; a closed panel stays closed.
# Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/floating_panel_minimized_after_show.cpp framework/FloatingPanelWindow.cpp
               framework/FloatingPanelWindow.hpp)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # The X11 owner and task bar state in framework/FloatingPanelWindow.cpp.
  target_link_libraries(test_app PRIVATE X11::xcb)
endif()
