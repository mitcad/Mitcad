# SPDX-License-Identifier: MIT
# A design's purchased items in the application (mitcad#5005): the dialog's
# fields of a query's item, the add and edit commands, which Bill of
# Materials rows are the design's own items and which of their cells can be
# typed in: plain Qt Core.
target_sources(test_app PRIVATE tests/purchased_items.cpp build/PurchasedItems.cpp build/PurchasedItems.hpp)
