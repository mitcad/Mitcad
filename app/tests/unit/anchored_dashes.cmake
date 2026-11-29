# SPDX-License-Identifier: MIT
# The hidden-edge styles' dashes on the edges themselves (mitcad#2661):
# OCCT's points and transformations only (gp: TKMath).
target_sources(test_app PRIVATE tests/anchored_dashes.cpp view/AnchoredDashes.cpp view/AnchoredDashes.hpp)
target_link_libraries(test_app PRIVATE TKMath)
