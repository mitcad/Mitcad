# SPDX-License-Identifier: MIT
# Point at Body Center of Mass (mitcad#4148) with the real kernel: the
# construction point at a box's, a revolved body's and an L-shaped plate's
# volume centroid, within 1e-6 mm of the center of mass Physical Properties
# measures; unchanged by a material; the plate's, in another component,
# linked from its occurrence, follows the occurrence's move and an upstream
# edit; an axis and a plane through the point; a surface body refused.
add_test(NAME cli.point_body_center
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/point_body_center.json")
