# SPDX-License-Identifier: MIT
# Menu rows that leave their menu open (mitcad#5424): marked rows chosen by
# a click, Return, Enter or Space toggle and the menu stays shown; other
# rows, a submenu's row and Esc close it as before. Qt Core, Gui and
# Widgets.
target_sources(test_app PRIVATE tests/menu_keep_open.cpp framework/MenuKeepOpen.cpp framework/MenuKeepOpen.hpp)
