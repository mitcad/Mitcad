# SPDX-License-Identifier: MIT
# What the view no longer shows, freed in slices (mitcad#6402;
# view/LateRelease.hpp, header only): plain C++.
target_sources(test_app PRIVATE tests/late_release.cpp view/LateRelease.hpp)
