# SPDX-License-Identifier: MIT
# The holder question for Rigid Group with the picks in a linked design
# (mitcad#4009): Flexible offered as for Joint, its texts and notice, and
# nothing asked once the placement is Flexible. browser/JointHolderQuestion.cpp
# comes with tests/unit/joint_holder_question.cmake.
target_sources(test_app PRIVATE tests/joint_holder_rigid_group_4009.cpp)
