# SPDX-License-Identifier: MIT
# The command panel's choice tile at the Floating panel's width, a narrow
# one and a larger text size (mitcad#3104, GitHub mitcad/Mitcad#1093): plain
# Qt Widgets.
target_sources(test_app PRIVATE tests/choice_tile_button.cpp framework/ChoiceTileButton.cpp
               framework/ChoiceTileButton.hpp framework/KeyboardStop.cpp framework/KeyboardStop.hpp)
