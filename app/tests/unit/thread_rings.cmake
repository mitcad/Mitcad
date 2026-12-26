# SPDX-License-Identifier: MIT
# The rings that show cosmetic threads (mitcad#6716): a part's made once for
# all its occurrences; Qt Core and OCCT's points and placements only (gp,
# TopLoc: TKMath).
target_sources(test_app PRIVATE tests/thread_rings.cpp view/ThreadRings.cpp view/ThreadRings.hpp)
target_link_libraries(test_app PRIVATE TKMath)
