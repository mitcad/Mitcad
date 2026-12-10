# SPDX-License-Identifier: MIT
# The holder question with the picks in a linked design (mitcad#4005): the
# Flexible and Edit in Place offers, their texts, buttons and box, the steps
# without the preference, and the linked notice's added sentence. Qt Widgets
# on the offscreen platform; browser/JointHolderQuestion.cpp comes with
# tests/unit/joint_holder_question.cmake and files/LinkedFiles.cpp with
# tests/unit/linked_files.cmake.
target_sources(test_app PRIVATE tests/joint_holder_linked_4005.cpp)
