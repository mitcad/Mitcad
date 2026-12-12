# SPDX-License-Identifier: MIT
# A kept arrangement's floating panel that is the system's window
# (mitcad#4334): shown once, as the system's window, at its kept place, in
# a new design, on Apply and in a new window; docked when its screen is gone
# or its frame is off its screen. Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/floating_panel_restore.cpp framework/DockState.cpp framework/DockState.hpp
               framework/FloatingPanelWindow.cpp framework/FloatingPanelWindow.hpp framework/WindowPlace.cpp
               framework/WindowPlace.hpp)
