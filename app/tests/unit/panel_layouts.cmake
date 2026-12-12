# SPDX-License-Identifier: MIT
# Panel layouts and design tags (mitcad#3634): the captured layouts' list,
# a design's own arrangement, a dock state in a group of the settings, the
# docks' shapes compared, a floating frame under another, the tags' colors,
# the next tag, a design's settings key and kept tab color: Qt Widgets on
# the offscreen platform. framework/WindowStyle.cpp, which other files list
# here, paints the design's dot from framework/DesignTags.cpp.
target_sources(test_app PRIVATE tests/panel_layouts.cpp framework/PanelLayouts.cpp framework/PanelLayouts.hpp
               framework/DesignTags.cpp framework/DesignTags.hpp framework/DockState.cpp
               framework/DockState.hpp framework/WindowPlace.cpp framework/WindowPlace.hpp
               framework/FloatingPanelWindow.cpp framework/FloatingPanelWindow.hpp)
