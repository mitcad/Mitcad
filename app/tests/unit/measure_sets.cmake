# SPDX-License-Identifier: MIT
# Measure's face sets and a sheet's Flat Pattern rows (mitcad#5421): plain
# Qt Core; the lengths' texts by LengthUnits, which
# tests/unit/measure_readout.cmake adds to test_app.
target_sources(test_app PRIVATE tests/measure_sets.cpp commands/MeasureSets.cpp commands/MeasureSets.hpp)
