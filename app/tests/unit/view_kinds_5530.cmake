# SPDX-License-Identifier: MIT
# View › Show's finer kinds and its subassembly scope in the document
# snapshot (mitcad#5530): each feature's kind, the whole design's kinds,
# one occurrence's kinds there and below it only, and what is hidden above
# an occurrence (DocumentSnapshot from document_snapshot.cmake).
target_sources(test_app PRIVATE tests/view_kinds_5530.cpp)
