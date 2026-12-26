# SPDX-License-Identifier: MIT
# The users' names in a report's log (mitcad#6885): marked where they are
# logged (mcp/LogNames.hpp), masked by report/ReportText.cpp. That and
# mcp/LogRing.cpp are in test_app already, as are the sources of the
# application's own lines the test reads (place_dialogs.cmake,
# cloud_links.cmake, board_stand_ins_choice.cmake, draft_xref_report.cmake,
# draft_recover_report.cmake, start_browser.cmake).
target_sources(test_app PRIVATE tests/log_names.cpp)
