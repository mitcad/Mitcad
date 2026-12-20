# SPDX-License-Identifier: MIT
# Joints and motion links named after their type (mitcad#5485): the
# preferences, the command options they add and Preferences' check boxes,
# each second enabled only while its first is checked. Qt Widgets on the
# offscreen platform.
target_sources(test_app PRIVATE tests/joint_naming_5485.cpp commands/JointNaming.cpp commands/JointNaming.hpp)
