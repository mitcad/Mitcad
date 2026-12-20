# SPDX-License-Identifier: MIT
# Recover of a damaged DXF or DWG file (mitcad#5229): the status line's
# words of an import answer's `recovered` and its log line, the files
# Recover takes and the mark an open takes once.
target_sources(test_app PRIVATE tests/draft_recover_report.cpp drawings/DraftRecoverReport.cpp
                                drawings/DraftRecoverReport.hpp)
