# SPDX-License-Identifier: MIT
# The edits of a design's form held until they are applied together
# (mitcad#6708, forms/HeldEdits): which stay held, against a stand-in for
# the model's `form` query. forms/FormData.cpp is in test_app already
# (parameter_form.cmake).
target_sources(test_app PRIVATE tests/held_edits.cpp forms/HeldEdits.cpp forms/HeldEdits.hpp)
