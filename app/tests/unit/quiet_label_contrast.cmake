# SPDX-License-Identifier: MIT
# The quiet texts of the chat, the community picker, the policy dialog, the
# drawing workspace, the message history and the Make card in a theme color
# of at least 4.5:1, none a disabled label (mitcad#6415), in the sources, read
# from the source tree; the chat's and the Make card's in the layout's quiet
# role (mitcad#6455). The layout comes with browser_roles.cmake; Theme.cpp is
# in test_app already.
target_sources(test_app PRIVATE tests/quiet_label_contrast.cpp)
set_source_files_properties(tests/quiet_label_contrast.cpp PROPERTIES
  COMPILE_DEFINITIONS "MITCAD_TEST_APP_SOURCES=\"${CMAKE_CURRENT_SOURCE_DIR}\"")
