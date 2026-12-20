# SPDX-License-Identifier: MIT
# Scroll bars on a card (mitcad#5571): no track and no filled corner on a
# card's material, a box of the material on a bare card, the style's own
# bar off a card; GlassCard's mark. Qt Widgets on the offscreen platform;
# the card's own sources and the ones it calls come with
# browser_roles.cmake.
target_sources(test_app PRIVATE tests/card_scroll_bar.cpp framework/IconSizeStyle.cpp
               framework/IconSizeStyle.hpp framework/GlassCard.cpp framework/GlassCard.hpp)
