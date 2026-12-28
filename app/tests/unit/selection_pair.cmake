# SPDX-License-Identifier: MIT
# The selection card's values between two selected items (mitcad#6968):
# which picks it takes, how the measure query is given them and the rows;
# plain Qt Core (framework/Selection.cpp is in test_app already).
target_sources(test_app PRIVATE tests/selection_pair.cpp framework/SelectionPair.cpp framework/SelectionPair.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
