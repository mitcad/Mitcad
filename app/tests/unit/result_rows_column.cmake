# SPDX-License-Identifier: MIT
# The result rows' name column (mitcad#3723): a long name no longer puts
# another row's long value under its name. Qt Widgets on the offscreen
# platform; the rows' own sources and the card they place by, the rest it
# calls (the chrome style, the window style, the UI tests' sync) with
# tests/unit/browser_roles.cmake, Measure's readout in Inspection with
# tests/unit/measure_readout.cmake.
target_sources(test_app PRIVATE tests/result_rows_column.cpp framework/ResultRows.cpp framework/ResultRows.hpp
               framework/GlassCard.cpp framework/GlassCard.hpp framework/Dialogs.cpp framework/Dialogs.hpp
               framework/Theme.cpp)
