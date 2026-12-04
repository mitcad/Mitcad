# SPDX-License-Identifier: MIT
# Preferences › General › Default distance (mitcad#3245): kept with its unit,
# read as the same length in every design's unit, Off for 0 or what is no
# positive length: plain Qt Core.
target_sources(test_app PRIVATE tests/default_distance.cpp framework/DefaultDistance.cpp
               framework/DefaultDistance.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp)
