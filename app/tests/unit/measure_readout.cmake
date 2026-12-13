# SPDX-License-Identifier: MIT
# Measure's live readout in the view (mitcad#3551): the signed components'
# path, the callouts and their places on the screen, a callout's values on
# one decimal axis (mitcad#4540); plain Qt and OCCT's points (gp: TKMath),
# the texts by LengthUnits.
target_sources(test_app PRIVATE tests/measure_readout.cpp framework/MeasureReadout.cpp framework/MeasureReadout.hpp
               framework/AlignedValues.cpp framework/AlignedValues.hpp browser/DecimalAlign.cpp
               browser/DecimalAlign.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp)
target_link_libraries(test_app PRIVATE TKMath)
