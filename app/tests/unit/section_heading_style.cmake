# SPDX-License-Identifier: MIT
# Measure's result group headers and its History header as flat section
# headings (mitcad#5665): drawn alike folded, unfolded and hovered, at 0.85
# DemiBold in the quiet text's color, in either layout and theme. Qt Widgets on
# the offscreen platform; the same sources as tests/unit/result_rows_column.cmake.
target_sources(test_app PRIVATE tests/section_heading_style.cpp framework/ResultRows.cpp framework/ResultRows.hpp
               framework/AlignedValues.cpp framework/AlignedValues.hpp browser/DecimalAlign.cpp
               browser/DecimalAlign.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp
               framework/GlassCard.cpp framework/GlassCard.hpp framework/Dialogs.cpp framework/Dialogs.hpp
               framework/Theme.cpp)
