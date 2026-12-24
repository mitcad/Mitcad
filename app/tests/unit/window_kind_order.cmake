# SPDX-License-Identifier: MIT
# A window that keeps one kind resolves its owners kind by kind (mitcad#5721):
# the same items as resolving all, fewer resolved; framework/Selection.cpp is
# in test_app already.
target_sources(test_app PRIVATE tests/window_kind_order.cpp)
