# SPDX-License-Identifier: MIT
# A surface loft through smooth closed sections with four rails stays
# tangent across its rails (mitcad#5697): three ellipses and four
# quadratic rails that cut them in different shares, the faces' normals
# along every rail within 1e-5 rad, the rails and the sections on the
# loft; with two of the rails too; squares with rails at their corners
# keep the corners.
target_sources(test_geometry_loft_shell PRIVATE tests/test_loft_rails_tangent.cpp)
add_test(NAME geometry.loft_rails_tangent COMMAND test_geometry_loft_shell loft_rails_tangent)
set_tests_properties(geometry.loft_rails_tangent PROPERTIES TIMEOUT 300)
