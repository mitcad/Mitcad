# SPDX-License-Identifier: MIT
# The constraints and dimensions a sketch curve or point shows while the
# pointer rests on it, and the choice of Hide/Show Constraints and
# Dimensions (mitcad#3205): on the sketch model's data, plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_hover_reveal.cpp sketch/HoverReveal.cpp)
