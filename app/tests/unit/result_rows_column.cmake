# SPDX-License-Identifier: MIT
# The result rows' one name column and one decimal axis for every row of
# the card (mitcad#4540): the pair's values and the groups' on one axis, a
# narrow card with every value under its name. Qt Widgets on the offscreen
# platform; the rows' own sources, the values' layout and the card they
# place by, the rest it calls (the chrome style, the window style, the UI
# tests' sync) with tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/result_rows_column.cpp framework/ResultRows.cpp framework/ResultRows.hpp
               framework/AlignedValues.cpp framework/AlignedValues.hpp browser/DecimalAlign.cpp
               browser/DecimalAlign.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp
               framework/GlassCard.cpp framework/GlassCard.hpp framework/Dialogs.cpp framework/Dialogs.hpp
               framework/Theme.cpp)
