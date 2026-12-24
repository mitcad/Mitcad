# SPDX-License-Identifier: MIT
# Recognize Threads' rows (mitcad#5978): their lengths in the design's unit,
# millimetres and inches, the designation as it is.
target_sources(test_app PRIVATE tests/recognized_thread_text.cpp browser/RecognizedThreadText.cpp
               browser/RecognizedThreadText.hpp framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp)
