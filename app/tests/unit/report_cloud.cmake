# SPDX-License-Identifier: MIT
# Feedback and error reports through MitCad Cloud (mitcad#1961): a report's
# sections in their visibility groups, the parts sent (text, diagnostics,
# recent log, contact), the kind, the platform's name. ReportText is in
# test_app already.
target_sources(test_app PRIVATE tests/report_cloud.cpp)
