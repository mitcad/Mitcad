# SPDX-License-Identifier: MIT
# Drafts of a closed inner wall whose seam ends at a corner of its outline
# (the inner wall of a cutter's teeth, reduced): built one side and both
# sides with the volumes worked out here, and a tilt past the rim refused in
# words on the face (mitcad#6375).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_seam_at_corner.cpp)
add_test(NAME geometry.draft_seam_at_corner COMMAND test_geometry_loft_shell draft_seam_at_corner)
# (The trace says where the draft moved the seam, or why it could not.)
set_tests_properties(geometry.draft_seam_at_corner PROPERTIES TIMEOUT 100
                     ENVIRONMENT "MITCAD_DRAFT_TRACE=1")
