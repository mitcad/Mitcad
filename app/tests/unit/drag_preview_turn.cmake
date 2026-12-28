# SPDX-License-Identifier: MIT
# When a joint drag asks for its next preview, and the answers a session
# keeps while a job only reads (mitcad#7018): plain Qt Core.
target_sources(test_app PRIVATE tests/drag_preview_turn.cpp DragPreviewTurn.hpp framework/KeptAnswers.hpp
               framework/QueryAnswer.hpp)
