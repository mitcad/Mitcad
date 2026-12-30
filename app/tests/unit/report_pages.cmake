# SPDX-License-Identifier: MIT
# A simulation study's report on paper (mitcad#7830): its figures and tables
# within the page on A4 and Letter, the headings again after a page break; the
# pages rendered with Qt PDF where the build has it (chat_references.cmake
# links it and sets MITCAD_QT_PDF). The pictures it draws are in test_app
# already (report_picture.cmake).
target_sources(test_app PRIVATE tests/report_pages.cpp simulate/ReportPages.cpp simulate/ReportPages.hpp)
