# SPDX-License-Identifier: MIT
# A draft of a cylinder's or cone's side through its apex is refused in
# words, a draft short of it builds the cone (mitcad#2982).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_through_apex.cpp)
add_test(NAME geometry.draft_through_apex COMMAND test_geometry_loft_shell draft_through_apex)
