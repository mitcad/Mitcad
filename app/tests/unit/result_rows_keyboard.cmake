# SPDX-License-Identifier: MIT
# The rows of an inspection's answer that have commands, from the keyboard
# (mitcad#7579): a row chosen and another beside it, the context menu, a
# group unfolded, the focus ring, the rows' accessible names, the keyboard
# kept in a new answer, and the rows sorted by their title (mitcad#7584). Qt
# Widgets on the offscreen platform; the same sources as
# tests/unit/result_rows_column.cmake.
target_sources(test_app PRIVATE tests/result_rows_keyboard.cpp framework/ResultRows.cpp framework/ResultRows.hpp
               framework/AlignedValues.cpp framework/AlignedValues.hpp browser/DecimalAlign.cpp
               browser/DecimalAlign.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp
               framework/GlassCard.cpp framework/GlassCard.hpp framework/Dialogs.cpp framework/Dialogs.hpp
               framework/Theme.cpp)
