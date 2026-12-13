# SPDX-License-Identifier: MIT
# The eyes of joint rows and of Joints folders (mitcad#4351): the document
# snapshot reads which joints are drawn, and a click's commands.
target_sources(test_app PRIVATE tests/joint_eyes.cpp browser/JointEyes.cpp browser/JointEyes.hpp
                                browser/DocumentSnapshot.cpp browser/DocumentSnapshot.hpp)
