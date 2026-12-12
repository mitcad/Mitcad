# SPDX-License-Identifier: MIT
# A drawing tool's value fields off its preview's curves, moved outward with
# a leader to their value (mitcad#4283): plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_field_clearance.cpp sketch/FieldClearance.cpp sketch/FieldClearance.hpp)
