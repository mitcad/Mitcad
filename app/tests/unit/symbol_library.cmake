# SPDX-License-Identifier: MIT
# The Symbol Library's lists (mitcad#6225): the translated names against the
# set's own files (core/drafting/src/symbols/standard), the recent symbols,
# and the list's rows and pictures against a stand-in of the model's
# answers. Plain Qt Widgets.
target_sources(test_app PRIVATE tests/symbol_library.cpp symbols/SymbolTexts.cpp symbols/SymbolTexts.hpp
                                symbols/SymbolList.cpp symbols/SymbolList.hpp symbols/SymbolPicture.cpp
                                symbols/SymbolPicture.hpp framework/UiSizes.cpp framework/UiSizes.hpp
                                drawings/DraftingTiles.cpp drawings/DraftingTiles.hpp
                                drawings/DraftBackground.cpp drawings/DraftBackground.hpp)
qt_add_resources(test_app symbol_library_set PREFIX /symbol-library
                 BASE "${CMAKE_CURRENT_SOURCE_DIR}/../core/drafting/src/symbols/standard"
                 FILES "${CMAKE_CURRENT_SOURCE_DIR}/../core/drafting/src/symbols/standard/electrical.txt"
                       "${CMAKE_CURRENT_SOURCE_DIR}/../core/drafting/src/symbols/standard/pneumatic.txt")
