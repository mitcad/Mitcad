# SPDX-License-Identifier: MIT
# Shaded with Hidden Edges on Hover's hidden edges (mitcad#5425): the
# HoverHiddenEdge role's contrast on the body's faces and the hovered
# face's tint; the role table is Theme.cpp's, already in test_app.
target_sources(test_app PRIVATE tests/hover_hidden_edge_role.cpp)
