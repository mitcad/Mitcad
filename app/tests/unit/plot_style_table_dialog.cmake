# SPDX-License-Identifier: MIT
# The Plot Style Table editor (mitcad#5328): the dialog on tables of the
# test's own, what each change asks of the model, a refusal said, and the
# styles above the settings in a narrow window; Qt Widgets on the offscreen
# platform.
target_sources(test_app PRIVATE tests/plot_style_table_dialog.cpp drawings/PlotStyleTableDialog.cpp
               drawings/PlotStyleTableDialog.hpp drawings/DraftLayerList.cpp drawings/DraftLayerList.hpp
               framework/DialogFolders.cpp framework/DialogFolders.hpp framework/Dialogs.cpp framework/Dialogs.hpp
               framework/FlowLayout.cpp framework/FlowLayout.hpp)
