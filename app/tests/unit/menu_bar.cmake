# SPDX-License-Identifier: MIT
# The setting, a watched bar's height, the menus' names and the focus:
# Qt Core, Gui and Widgets; the ☰ menu keeps its submenus open with
# SubmenuKeeper (mitcad#3505).
target_sources(test_app PRIVATE tests/menu_bar.cpp framework/MenuBarReveal.cpp framework/MenuBarReveal.hpp
               framework/EnterRepeat.cpp framework/EnterRepeat.hpp framework/SubmenuKeeper.cpp
               framework/SubmenuKeeper.hpp)
