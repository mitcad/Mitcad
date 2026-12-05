# SPDX-License-Identifier: MIT
# Sort menus (mitcad#3260): the setting, its notifier, the sorted order and
# the menus sorted where they are or as a copy. Qt Core, Gui and Widgets.
target_sources(test_app PRIVATE tests/menu_sort.cpp framework/MenuSort.cpp framework/MenuSort.hpp
               framework/Language.cpp framework/Language.hpp)
