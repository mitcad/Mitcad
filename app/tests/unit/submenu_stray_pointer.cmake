# SPDX-License-Identifier: MIT
# A submenu kept open while the pointer strays off the menus (mitcad#2998,
# GitHub #997) and while it leaves the menu straight from the submenu's
# entry (mitcad#3505): menus made under the application's style
# IconSizeStyle, kept by SubmenuKeeper; Qt Core, Gui and Widgets.
target_sources(test_app PRIVATE tests/submenu_stray_pointer.cpp framework/IconSizeStyle.cpp
               framework/IconSizeStyle.hpp framework/SubmenuKeeper.cpp framework/SubmenuKeeper.hpp)
