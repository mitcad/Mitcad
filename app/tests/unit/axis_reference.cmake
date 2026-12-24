# SPDX-License-Identifier: MIT
# The geometry a support's or load's axis follows in the Simulate workspace:
# read into the panel and written back.
target_sources(test_app PRIVATE tests/axis_reference.cpp simulate/AxisReference.cpp simulate/AxisReference.hpp)
