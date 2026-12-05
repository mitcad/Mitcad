# SPDX-License-Identifier: MIT
# File › Project › Export Drawing Pack… (mitcad#3493): the dialog with a
# window of the test's own (reading, naming and writing stubbed), and the
# items of a design's rows; plain Qt Widgets and the model messages'
# translation, no bridge (files/DrawingPack.cpp is the application's and
# mitcad-cli's).
target_sources(test_app PRIVATE tests/drawing_pack.cpp files/DrawingPackDialog.cpp files/DrawingPackDialog.hpp
               files/DrawingPackItems.cpp files/DrawingPackItems.hpp framework/ModelMessages.cpp
               framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)
