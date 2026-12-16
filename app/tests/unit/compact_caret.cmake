# SPDX-License-Identifier: MIT
# The top bar's shared caret (mitcad#5008): the list button's and the compact
# indicators' ˅, its line, ink and drawing (framework/CompactCaret.hpp).
target_sources(test_app PRIVATE tests/compact_caret.cpp framework/CompactCaret.cpp framework/CompactCaret.hpp)
