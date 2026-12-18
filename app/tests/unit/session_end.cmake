# SPDX-License-Identifier: MIT
# The end of the user's session asks nothing (mitcad#5442): when the
# recovery copies are written and kept, and when windows close without
# questions. Plain Qt.
target_sources(test_app PRIVATE tests/session_end.cpp framework/SessionEnd.cpp framework/SessionEnd.hpp
               platform/SessionEndMessage.hpp)
if(WIN32)
  target_sources(test_app PRIVATE platform/windows/SessionEndMessage.cpp)
endif()
