# SPDX-License-Identifier: MIT
# The result row highlighted from the 3D view (mitcad#4674): HoverFill and
# its partner Text of the panel's theme on the Floating card, as drawn, in a
# wide and a narrow card and across a theme change. Qt Widgets on the
# offscreen platform; the same sources as tests/unit/result_rows_column.cmake.
target_sources(test_app PRIVATE tests/result_rows_highlight.cpp framework/ResultRows.cpp framework/ResultRows.hpp
               framework/AlignedValues.cpp framework/AlignedValues.hpp browser/DecimalAlign.cpp
               browser/DecimalAlign.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp
               framework/GlassCard.cpp framework/GlassCard.hpp framework/Dialogs.cpp framework/Dialogs.hpp
               framework/Theme.cpp)
