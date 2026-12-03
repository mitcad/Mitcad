# SPDX-License-Identifier: MIT
# Refine with AI in Send Feedback (mitcad#2626): the chat message for a wish
# and its context, the description's shape from feedback_refine's fields,
# the user's own text kept or replaced, the refusals and the note's life,
# plain Qt Core.
target_sources(test_app PRIVATE tests/feedback_refine.cpp report/FeedbackRefine.cpp report/FeedbackRefine.hpp)
