# SPDX-License-Identifier: MIT
# A block whose underside rises from z = -6, a bar with rounded long edges
# running slantwise out through its front wall, the wall's concave edges with
# the bar's side rounded with 3 (port patch 4314, mitcad#4314): the ball's
# contact leaves the wall across its convex edge with the rising underside
# short of the chain's end and rolls on over the wall's plane past the end,
# the underside's plane and the bottom's cutting the rounding; one valid
# solid, nothing below z = -6, no stub under the bar's other rounding, the
# end's corners where the stored designs have them, tight.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_bar_through_wall_end.cpp)
add_test(NAME geometry.fillet_bar_through_wall_end COMMAND test_geometry_fillet_f_n fillet_bar_through_wall_end)
set_tests_properties(geometry.fillet_bar_through_wall_end PROPERTIES TIMEOUT 600)
