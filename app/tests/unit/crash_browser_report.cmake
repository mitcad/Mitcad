# SPDX-License-Identifier: MIT
# A crash inside the web browser component's runtime (mitcad#5139): the
# crash report's browser line, CEF's frames told apart and the end of CEF's
# log; report/ReportText.cpp is in test_app already.
target_sources(test_app PRIVATE tests/crash_browser_report.cpp)
