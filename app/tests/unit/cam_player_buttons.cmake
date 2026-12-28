# SPDX-License-Identifier: MIT
# The CNC simulation's player (mitcad#7257): its buttons' icons, names and
# keys, and its spacing: Qt Widgets on the offscreen platform.
# cam/CamPlayerDock.cpp and what it needs come with cam_length_texts.cmake.
target_sources(test_app PRIVATE tests/cam_player_buttons.cpp framework/KeyNames.hpp)
