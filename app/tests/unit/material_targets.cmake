# SPDX-License-Identifier: MIT
# Material on a component's bodies (mitcad#3365): the material_targets
# answer read, when a pick asks first, what the question lists and what it
# says the pick replaces, the linked design's materials, and the Material
# tool's material kept once: plain Qt Core.
target_sources(test_app PRIVATE tests/material_targets.cpp print/MaterialTargets.cpp print/MaterialTargets.hpp)
