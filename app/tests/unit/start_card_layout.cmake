# SPDX-License-Identifier: MIT
# The Start page's design cards in the Cards view (mitcad#2862): the name's
# header row beside the star's hit area, a missing file's whole warning, its
# location and Remove each in a place of their own at the narrowest card and
# wider ones, with longer translated texts and a larger font; the title
# without the suffix the type pill shows. Plain Qt Gui (font metrics).
target_sources(test_app PRIVATE tests/start_card_layout.cpp files/StartCardLayout.cpp files/StartCardLayout.hpp)
