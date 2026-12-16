# SPDX-License-Identifier: MIT
# A key of a non-Latin layout by its place on the keyboard (mitcad#5001):
# the native codes of the Latin letters and digits on each platform, and
# which keys are matched by their place.
target_sources(test_app PRIVATE tests/key_position.cpp framework/KeyPosition.cpp framework/KeyPosition.hpp)
