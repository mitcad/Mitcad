# SPDX-License-Identifier: MIT
# The Quick Select and Image Adjust dialogs of 2D drafting (mitcad#5453):
# their choices against a stand-in of the model's answers, the filter they
# build, a refusal kept in the dialog, the values told as they change.
# Plain Qt Widgets.
target_sources(test_app PRIVATE tests/draft_dialogs.cpp drawings/DraftQuickSelectDialog.cpp
                                drawings/DraftQuickSelectDialog.hpp drawings/DraftImageAdjustDialog.cpp
                                drawings/DraftImageAdjustDialog.hpp)
