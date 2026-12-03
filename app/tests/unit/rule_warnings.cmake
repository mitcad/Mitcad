# SPDX-License-Identifier: MIT
# A configuration rule that warns without refusing (mitcad#2691): the rule
# editor's warn block, its JSON and its text line, and the form panel's
# warning notice. Qt Widgets on the offscreen platform. The rule blocks
# (rule_blocks.cmake), the form panel (parameter_form.cmake) and
# framework/NoticeLevel.cpp (notice_level.cmake) are in test_app already.
target_sources(test_app PRIVATE tests/rule_warnings.cpp)
