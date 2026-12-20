# SPDX-License-Identifier: MIT
# Typed text over the model space's drawing area goes to the drafting
# command line before the window's shortcuts (mitcad#5739); plain Qt Core.
target_sources(test_app PRIVATE tests/draft_typed_key.cpp drawings/DraftTypedKey.hpp)
