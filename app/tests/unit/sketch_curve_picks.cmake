# SPDX-License-Identifier: MIT
# Which sketch curves the commands' inputs take, and how often their pick
# tests read the sketch (mitcad#6628, mitcad#6639): plain Qt Core and the
# command context's interface (framework/Selection.cpp is in test_app already).
target_sources(test_app PRIVATE tests/sketch_curve_picks.cpp commands/SketchCurvePicks.cpp
               commands/SketchCurvePicks.hpp commands/SpatialPaths.cpp commands/SpatialPaths.hpp
               framework/Command.cpp framework/Command.hpp)
