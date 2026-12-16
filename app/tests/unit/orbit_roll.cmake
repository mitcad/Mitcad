# SPDX-License-Identifier: MIT
# Roll near the edge (mitcad#5006): the band along the view's edges and the
# angle a pointer sweeps about the view's centre: plain Qt Core.
target_sources(test_app PRIVATE tests/orbit_roll.cpp view/OrbitRoll.hpp)
