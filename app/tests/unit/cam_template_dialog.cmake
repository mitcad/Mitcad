# SPDX-License-Identifier: MIT
# Insert Template…'s notes on the machine's tools in the design's length unit
# (mitcad#6644, mitcad#6655, mitcad#6657) and its refused Hole Selection (mitcad#6650,
# mitcad#6652): the dialog against a stand-in of the model's answers, with cam_length_texts.cmake's
# cam/CamMessages.cpp and the libraries' places. Plain Qt Widgets; framework/Theme.cpp is in test_app
# already.
target_sources(test_app PRIVATE tests/cam_template_dialog.cpp cam/CamTemplateDialog.cpp cam/CamTemplateDialog.hpp
               cam/CamMessages.cpp cam/CamMessages.hpp framework/LengthUnits.cpp framework/LengthUnits.hpp
               framework/ModelMessages.cpp framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp
               print/ComboHeading.cpp print/ComboHeading.hpp print/LibraryPlaces.cpp print/LibraryPlaces.hpp)
