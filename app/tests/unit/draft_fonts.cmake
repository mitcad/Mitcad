# SPDX-License-Identifier: MIT
# A drawing's shape font substitutions as one report (mitcad#4903): the
# message with the count, Font Substitutions' lines and the log lines from
# the model's drafting_fonts answer; the font folders and map file.
# DraftFontReport.cpp, not DraftFonts.cpp: the text styles' font resolver
# there needs the font files of Preferences (sketch/FontFiles.cpp).
target_sources(test_app PRIVATE tests/draft_fonts.cpp drawings/DraftFontReport.cpp drawings/DraftFonts.hpp)
