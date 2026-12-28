# SPDX-License-Identifier: MIT
# The player of a drop study's motion (mitcad#7256): its buttons' icons, names
# and keys, and its spacing: Qt Widgets on the offscreen platform.
# simulate/DropResults.cpp comes with drop_results.cmake.
target_sources(test_app PRIVATE tests/drop_player.cpp simulate/DropPlayerDock.cpp simulate/DropPlayerDock.hpp)
