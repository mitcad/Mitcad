# SPDX-License-Identifier: MIT
# A probe, not registered as a test (mitcad#2594): the thin wall along an
# open spline drawn through points against an arch by its control points,
# the open wire's offset and the band between its sides step by step, and
# what BRepCheck refuses in the band.
target_sources(test_geometry_loft_shell PRIVATE tests/probe_thin_open_spline.cpp)
