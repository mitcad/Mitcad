# SPDX-License-Identifier: MIT
# A disabled toolbar button's right-click menu (mitcad#6386): asked for as
# an enabled one's is, a left click still nothing; plain Qt Widgets.
target_sources(test_app PRIVATE tests/disabled_button_menu.cpp framework/DisabledButtonMenu.hpp)
