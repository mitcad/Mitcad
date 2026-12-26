# SPDX-License-Identifier: MIT
# A window closed while a menu of it is open goes only once execMenu has
# returned (mitcad#6568, GitHub mitcad/Mitcad#1923): execMenu,
# releaseMenusOf and deleteAfterMenus of Dialogs, with the sorted copies of
# MenuSort. Qt Core, Gui and Widgets.
target_sources(test_app PRIVATE tests/menu_window_close.cpp framework/Dialogs.cpp framework/Dialogs.hpp
               framework/MenuSort.cpp framework/MenuSort.hpp framework/Language.cpp framework/Language.hpp)
