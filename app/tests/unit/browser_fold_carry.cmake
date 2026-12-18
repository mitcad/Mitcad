# SPDX-License-Identifier: MIT
# The Browser's fold states that follow a component's rows to a new place:
# an occurrence moved to another parent (mitcad#3632), its Undo and Redo,
# a component placed twice, several moved at once (BrowserPanel's
# movedOccurrences and moveFoldKeys, and a panel rebuilt from snapshots);
# a pasted copy's rows as its source's (mitcad#3665: Paste, Paste New, a
# copy of bodies only, a refused paste; carryFoldFrom and carryFoldTo);
# an inserted component's rows folded, its parents open (mitcad#5418:
# foldInserted, one and several designs, a component placed twice).
# Qt Widgets on the offscreen platform; the panel, the chrome style and the
# panels' row style come with tests/unit/browser_roles.cmake.
target_sources(test_app PRIVATE tests/browser_fold_carry.cpp)
