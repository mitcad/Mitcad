# SPDX-License-Identifier: MIT
# Sketch length decimal places (mitcad#3401): the readouts' texts (a
# header) and the Units dialog's unit and places; plain Qt Widgets.
target_sources(test_app PRIVATE tests/sketch_length_decimals.cpp browser/UnitsDialog.cpp browser/UnitsDialog.hpp
               sketch/SketchLengthText.hpp)
