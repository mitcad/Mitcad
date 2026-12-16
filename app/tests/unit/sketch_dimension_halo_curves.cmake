# SPDX-License-Identifier: MIT
# Dimension halos kept off the sketch curves (mitcad#4948, Cloud report
# #1912): which halos reach a curve, and the halo layer the curves' strokes
# are cut out of, at device pixel ratios 1 and 2; Qt Gui (QImage, QPainter).
target_sources(test_app PRIVATE tests/sketch_dimension_halo_curves.cpp sketch/DimensionHaloCurves.cpp
               sketch/DimensionHaloCurves.hpp)
