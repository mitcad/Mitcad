# SPDX-License-Identifier: MIT
# The ends no handler of the process is called for (mitcad#7060): the
# report the crash module writes and what Windows' application log tells of
# an end. report/ReportText.cpp and framework/SessionLog.cpp are in test_app
# already.
target_sources(test_app PRIVATE tests/process_end_reports.cpp framework/EndRecord.cpp framework/EndRecord.hpp
               report/FailFastReport.hpp)
