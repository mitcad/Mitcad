# SPDX-License-Identifier: MIT
# The Browser's body icons by the body's kind (mitcad#4534): the solid's
# cube, a surface body's sheet and a mesh body's triangles in the Bodies
# folder, a folder of it, a construction set and a selection set, built
# from a snapshot (BrowserPanel, whose sources browser_roles.cmake gives
# test_app; the snapshot's lookups, DocumentSnapshot from
# document_snapshot.cmake), and the three icons drawn apart.
target_sources(test_app PRIVATE tests/browser_body_kind_icons.cpp)
