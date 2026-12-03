# SPDX-License-Identifier: MIT
# Whether MitCad Cloud links reach this MitCad (mitcad#2450): the scheme's
# handler checked and registered against a test's location (a scratch key
# under HKEY_CURRENT_USER\Software\MitcadTest on Windows, scratch XDG
# folders on Linux, macOS's system calls stood in for), the start's
# question's rules, the preference and the words.
target_sources(test_app PRIVATE tests/link_scheme.cpp cloud/LinkScheme.cpp cloud/LinkScheme.hpp)
if(WIN32)
  target_link_libraries(test_app PRIVATE shell32)
endif()
