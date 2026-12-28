# SPDX-License-Identifier: MIT
# Menus that hold one entry in place of a submenu of one (mitcad#7264). Qt
# Core, Gui and Widgets.
target_sources(test_app PRIVATE tests/short_menus.cpp
               framework/KindSubmenu.cpp framework/KindSubmenu.hpp
               browser/ParameterPathMenu.cpp browser/ParameterPathMenu.hpp
               cam/ToolTargets.cpp cam/ToolTargets.hpp)
