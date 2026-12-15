# SPDX-License-Identifier: MIT
# Intersection Curve in Sketch › Create › Project / Intersect (mitcad#4713):
# the shipped default layout (its resource from command_layout.cmake) with
# the command a repeat there after Intersect with Options…, its home still
# Solid › Create › Curves; plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_intersection_curve_entry.cpp framework/CommandLayout.cpp
               framework/CommandLayout.hpp)
