# SPDX-License-Identifier: MIT
# The guide step's callout moved by hand (mitcad#3133): a press that stays
# a click, a drag past the drag distance, the place kept inside a smaller
# window and given back in a larger one, a double-click's reset; plain Qt
# Core.
target_sources(test_app PRIVATE tests/guide_callout_place.cpp tutorials/GuideCalloutPlace.hpp)
