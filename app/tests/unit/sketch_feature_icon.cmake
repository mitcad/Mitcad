# SPDX-License-Identifier: MIT
# The sketch features' icons stand apart from the solid features' in the
# timeline and the History list (mitcad#2785): their accent, its contrast
# and hue on both themes, and their outlines with the colours muted.
target_sources(test_app PRIVATE tests/sketch_feature_icon.cpp browser/DocumentSnapshot.cpp
               browser/DocumentSnapshot.hpp)
