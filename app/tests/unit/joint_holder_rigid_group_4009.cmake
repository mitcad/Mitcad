# SPDX-License-Identifier: MIT
# The holder question for Rigid Group with the picks in a linked design
# (mitcad#4009): its texts and notice.
target_sources(test_app PRIVATE tests/joint_holder_rigid_group_4009.cpp browser/JointHolderQuestion.cpp
               browser/JointHolderQuestion.hpp)
