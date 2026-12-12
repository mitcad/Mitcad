# SPDX-License-Identifier: MIT
# Deleting a joint keeps the body of the part it placed, on the reported
# design of GitHub #1490 (mitcad#4329): with Joint1 deleted, the dovetail
# goes back to its stored placement, inside the tool of another component's
# automatic-scope cut; its body stays with its volume, the cut warns that it
# leaves a whole body of another component as it is, and nothing fails; undo
# brings the joint back without the warning, redo deletes it again.
# Skipped without `github-1490/` under MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_joint_delete_keeps_body_reported.cpp)
add_test(NAME core.joint_delete_keeps_body_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/joint-delete-keeps-body-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/joint-delete-keeps-body-reported-test.cmake")
set_tests_properties(core.joint_delete_keeps_body_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "joint delete keeps body reported: skipped" TIMEOUT 900)
