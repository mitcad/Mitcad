# SPDX-License-Identifier: MIT
# A Timeline strip cell's and the marker's tooltip placed clear of the cell
# (mitcad#6004): above it, below only where the screen has no room above,
# moved in from the screen's edges; plain Qt Core.
target_sources(test_app PRIVATE tests/timeline_tip_place.cpp browser/TimelineTipPlace.hpp)
