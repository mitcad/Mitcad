# SPDX-License-Identifier: MIT
# External references loaded when a DXF file opens (mitcad#5192): the
# status line's warning with the count of the references not found or in a
# loop, and the log line, from the model's drafting_import_dxf answer.
target_sources(test_app PRIVATE tests/draft_xref_report.cpp drawings/DraftXrefReport.cpp drawings/DraftXrefReport.hpp)
