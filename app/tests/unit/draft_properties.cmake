# SPDX-License-Identifier: MIT
# The 2D drafting Properties section's rows (mitcad#5217): shown, chosen or
# typed from the model's drafting_properties answer, and what a change asks
# for. DraftLayerList.cpp, which holds them, comes with draft_layers.cmake.
target_sources(test_app PRIVATE tests/draft_properties.cpp)
