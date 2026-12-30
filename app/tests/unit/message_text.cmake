# SPDX-License-Identifier: MIT
# The text Copy Message, Copy All Messages and Copy File Path copy
# (mitcad#7827) and the paths of an import's missing files: plain Qt Core.
# framework/MessageLog.cpp comes with tests/unit/message_log.cmake, the
# levels with tests/unit/notice_level.cmake. framework/MessageMenu.cpp is for
# framework/MessageBand.cpp, which other tests list and which shows that menu.
target_sources(test_app PRIVATE tests/message_text.cpp framework/MessageText.cpp framework/MessageText.hpp
               framework/MessageMenu.cpp framework/MessageMenu.hpp files/IamMissingFiles.cpp
               files/IamMissingFiles.hpp)
