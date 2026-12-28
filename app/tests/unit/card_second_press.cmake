# SPDX-License-Identifier: MIT
# A double-click in the 3D view whose first click brought a card up under the
# pointer (mitcad#7652): Qt Widgets on the offscreen platform, with the cards'
# own class and what it needs.
target_sources(test_app PRIVATE tests/card_second_press.cpp framework/CardSecondPress.cpp
               framework/CardSecondPress.hpp framework/GlassCard.cpp framework/GlassCard.hpp)
