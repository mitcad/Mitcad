# SPDX-License-Identifier: MIT
# Recent Commands' place (mitcad#3849): centred until moved, a place moved
# within a screen and onto another kept, a disconnected screen and a smaller
# one fitted; the handle's move per window system (mitcad#3921); the width
# and the result list's columns (mitcad#4112); plain Qt
# Core and Gui.
target_sources(test_app PRIVATE tests/command_search_place.cpp framework/CommandSearchPlace.cpp
               framework/CommandSearchPlace.hpp framework/WindowPlace.cpp framework/WindowPlace.hpp)
