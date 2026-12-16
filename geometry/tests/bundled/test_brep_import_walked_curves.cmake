# SPDX-License-Identifier: MIT
# A stored body's B-spline face: its edges get their curves on it by a walk
# of its loops before healing, not by healing's search of the whole surface
# (mitcad#4954); a valid solid of the exact volume.
target_sources(test_geometry_base PRIVATE tests/test_brep_import_walked_curves.cpp)
add_test(NAME geometry.brep_import_walked_curves COMMAND test_geometry_base brep_import_walked_curves)
