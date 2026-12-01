# SPDX-License-Identifier: MIT
# Fit Point Spline's preview with fit points' own tangents (mitcad#2627).
target_sources(test_app PRIVATE tests/spline_tangent_preview.cpp sketch/SketchGeometry.cpp)
