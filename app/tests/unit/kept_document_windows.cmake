# SPDX-License-Identifier: MIT
# Document windows kept for reuse on native Wayland with NVIDIA's EGL, the
# end routines of such a run and the crash report's display platform
# (mitcad#4344): framework/DisplayPlatform.cpp and report/ReportText.cpp
# are in test_app already; framework/EndRoutines.hpp is a header.
target_sources(test_app PRIVATE tests/kept_document_windows.cpp)
