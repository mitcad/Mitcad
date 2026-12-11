# SPDX-License-Identifier: MIT
# A dressup refusal wider than a face beside its edge starts with MitCad's
# words, the geometry kernel's text in the detail only (mitcad#4111).
target_sources(test_geometry_chamfer PRIVATE tests/test_dressup_refusal_words.cpp)
add_test(NAME geometry.dressup_refusal_words COMMAND test_geometry_chamfer dressup_refusal_words)
