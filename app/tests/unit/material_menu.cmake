# SPDX-License-Identifier: MIT
# The design's and the recent rows, the recent list's order and length,
# read back from the settings, and when Replace Appearance asks
# (mitcad#1067); Appearance ▸'s rows and Material ▸'s library groups
# (mitcad#4924) and My Library ▸ (mitcad#8222): plain Qt Core.
target_sources(test_app PRIVATE tests/material_menu.cpp print/MaterialMenuChoices.cpp
               print/MaterialMenuChoices.hpp)
