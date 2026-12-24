# SPDX-License-Identifier: MIT
# An owner's parts of an object found without going through all of them each
# time (mitcad#5877, view/PickOwnParts.hpp): plain C++.
target_sources(test_app PRIVATE tests/pick_own_parts.cpp view/PickOwnParts.hpp)
