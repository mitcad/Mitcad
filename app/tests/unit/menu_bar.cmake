# SPDX-License-Identifier: MIT
# A watched bar's height and the focus: Qt Core, Gui and Widgets; the ☰
# menu keeps its submenus open with SubmenuKeeper (mitcad#3505) and sorts
# with MenuSort (mitcad#7914).
target_sources(test_app PRIVATE tests/menu_bar.cpp framework/MenuBarReveal.cpp framework/MenuBarReveal.hpp
               framework/EnterRepeat.cpp framework/EnterRepeat.hpp framework/SubmenuKeeper.cpp
               framework/SubmenuKeeper.hpp framework/MenuSort.cpp framework/MenuSort.hpp framework/Language.cpp
               framework/Language.hpp)
