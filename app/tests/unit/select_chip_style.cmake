# SPDX-License-Identifier: MIT
# The command panel's selection chip in the panel's palette (mitcad#5965):
# plain Qt Gui (framework/Theme.cpp is in test_app already).
target_sources(test_app PRIVATE tests/select_chip_style.cpp framework/SelectChipStyle.cpp
               framework/SelectChipStyle.hpp)
