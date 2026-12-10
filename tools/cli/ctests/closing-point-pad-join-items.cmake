# SPDX-License-Identifier: MIT
# The stress corpus's pad and boss join items at a closed spline outline's
# closing point (mitcad#3274, follow-up of mitcad#2980; port patch 2979) at
# their other scales and gaps: a turned pad joined by Combine with its
# corner 0.000001 or 0.00001 mm inside the outline on prisms 2, 30, 500
# (plain and hollowed) and 1200 mm across, each one solid of eight faces
# that the item's next cut or split keeps one body (the split two), and the
# boss on the hollowed 1200 mm prism joined by the Cylinder feature: no body
# of its own, its volume added.
add_test(NAME cli.closing_point_pad_join_items
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/closing_point_pad_join_items.json")
set_tests_properties(cli.closing_point_pad_join_items PROPERTIES TIMEOUT 600)
