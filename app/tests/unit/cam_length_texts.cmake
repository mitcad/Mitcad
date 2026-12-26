# SPDX-License-Identifier: MIT
# The CNC dialogs' feeds, length fields and model sentences in the design's
# length unit (mitcad#6456), the sentences also in the build's catalogues
# (MITCAD_TEST_TRANSLATIONS_DIR); Simulate's player for its section box
# (mitcad#6621), Qt Widgets on the offscreen platform, its colours
# (framework/Theme.cpp) in test_app already; what it says of the stock
# (mitcad#6774), with cam_toolpaths.cmake's cam/CamToolpaths.cpp.
target_sources(test_app PRIVATE tests/cam_length_texts.cpp cam/CamLengthBox.hpp cam/CamMessages.cpp
               cam/CamMessages.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp framework/ModelMessages.cpp
               framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp cam/CamPlayerDock.cpp
               cam/CamPlayerDock.hpp cam/CamPlayback.cpp cam/CamPlayback.hpp cam/CamMachinesShared.cpp
               cam/CamMachinesShared.hpp cam/CamStockWords.cpp cam/CamStockWords.hpp)
