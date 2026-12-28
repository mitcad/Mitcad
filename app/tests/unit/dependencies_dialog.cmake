# SPDX-License-Identifier: MIT
# Dependencies… (mitcad#5752): the rows in words, what a selection item
# asks the dependencies of, the window on a source of the test's own (Qt
# Widgets on the offscreen platform): navigation, the highlight and its
# end, Show Dependencies, What If; opened beside the view (mitcad#6964);
# what a row's dependency uses of its object and the points the view is
# framed by (mitcad#7005; header only: framework/ShownGeometry.hpp,
# view/FramedCorners.hpp). Its Fit icon's Icons.cpp is in test_app already.
target_sources(test_app PRIVATE tests/dependencies_dialog.cpp
               browser/DependenciesDialog.cpp browser/DependenciesDialog.hpp
               framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp framework/Dialogs.cpp)
