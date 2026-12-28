# SPDX-License-Identifier: MIT
# The Start page's cards made again while a card's context menu is open
# (mitcad#7207): framework/KeptCallback.hpp with execMenu of Dialogs and the
# cards' data of StartBrowser. Qt Core, Gui and Widgets.
target_sources(test_app PRIVATE tests/card_menu_rebuilt.cpp framework/KeptCallback.hpp framework/Dialogs.cpp
               framework/Dialogs.hpp framework/MenuSort.cpp framework/MenuSort.hpp framework/Language.cpp
               framework/Language.hpp files/StartBrowser.cpp files/StartBrowser.hpp)
