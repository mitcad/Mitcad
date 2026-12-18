# SPDX-License-Identifier: MIT
# A submenu that fills itself as it opens, opened by Qt's delayed popup
# (the pointer resting on its row) with Sort menus off and on (mitcad#5273):
# fillMenuWhenShown and the sorted copies of MenuSort. Qt Core, Gui and
# Widgets.
target_sources(test_app PRIVATE tests/menu_delayed_fill.cpp framework/MenuFill.cpp framework/MenuFill.hpp
               framework/MenuSort.cpp framework/MenuSort.hpp framework/Language.cpp framework/Language.hpp)
