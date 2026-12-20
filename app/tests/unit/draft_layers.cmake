# SPDX-License-Identifier: MIT
# The 2D drafting layer list (mitcad#4743): its rows from the model's
# drafting_layers answer and what a click or an edit in place asks for.
target_sources(test_app PRIVATE tests/draft_layers.cpp drawings/DraftLayerList.cpp drawings/DraftLayerList.hpp)
