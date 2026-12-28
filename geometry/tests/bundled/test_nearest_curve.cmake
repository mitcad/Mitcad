# SPDX-License-Identifier: MIT
# Curves taken to their nearest points on faces (mitcad#6977): a spline over a
# cylinder, a circle round one, a line over a sphere's pole and a line over a
# box's sharp edge, each point the nearest of the source's; refused where the
# source passes the faces' edges, where the nearest point jumps, where the
# curve folds back and where it is one point.
target_sources(test_geometry_surfaces PRIVATE tests/test_nearest_curve.cpp)
add_test(NAME geometry.nearest_curve COMMAND test_geometry_surfaces nearest_curve)
