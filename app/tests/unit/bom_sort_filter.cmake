# SPDX-License-Identifier: MIT
# Sorting and quick filters of the Bill of Materials window (mitcad#4627):
# the three states of a header, numbers, item numbers and text compared,
# the filters' wildcards and case, filters combined, a structured list
# sorted among siblings with a match's parents kept, and the table as
# copied, saved and printed: plain Qt Core.
target_sources(test_app PRIVATE tests/bom_sort_filter.cpp build/BomSortFilter.cpp build/BomSortFilter.hpp
               browser/NameMatcher.cpp browser/NameMatcher.hpp)
