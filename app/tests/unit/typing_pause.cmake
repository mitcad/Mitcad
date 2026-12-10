# SPDX-License-Identifier: MIT
# The search once the typing pauses (mitcad#3997): several keys run the
# search once, with the text typed last; Return at once: plain Qt Core.
target_sources(test_app PRIVATE tests/typing_pause.cpp library/TypingPause.cpp library/TypingPause.hpp)
