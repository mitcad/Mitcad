# SPDX-License-Identifier: MIT
# Rows added, extended and updated, gone, cleared, copied: plain Qt Core;
# the copy's design unit (mitcad#4288, LengthUnits) with
# tests/unit/measure_readout.cmake.
target_sources(test_app PRIVATE tests/measure_history.cpp commands/MeasureHistory.cpp
               commands/MeasureHistory.hpp)
