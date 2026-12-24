# SPDX-License-Identifier: MIT
# How long a slice of a large selection's highlights works (mitcad#5721,
# view/HighlightSlice.hpp): plain C++.
target_sources(test_app PRIVATE tests/highlight_slice.cpp view/HighlightSlice.hpp)
