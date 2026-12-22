# SPDX-License-Identifier: MIT
# The Affected components row where the cut's boolean failed (mitcad#5895):
# plain words, marked failed, its places on hover; the panel's sources come
# with cut_targets.cmake, its colours and icons with the Theme and the
# notice levels already in test_app.
target_sources(test_app PRIVATE tests/cut_targets_failed.cpp)
