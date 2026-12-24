# SPDX-License-Identifier: MIT
# The picks' search trees built as OCCT builds them, and timed (mitcad#5877,
# view/PickTreeBuilder.hpp): OCCT's bounding volume trees.
target_sources(test_app PRIVATE tests/pick_tree_builder.cpp view/PickTreeBuilder.hpp)
target_link_libraries(test_app PRIVATE TKMath TKernel)
