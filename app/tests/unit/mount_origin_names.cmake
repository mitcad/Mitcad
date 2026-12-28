# SPDX-License-Identifier: MIT
# A mount frame's joint origin in words in the Browser's and the timeline's
# rows, tooltips and search (mitcad#7050): a BrowserPanel, whose sources
# browser_roles.cmake gives test_app, and the timeline's own widget with its
# History list. The snapshot, the search, the preferences and the frames'
# names come with document_snapshot.cmake, app/CMakeLists.txt,
# browser_control_places.cmake and mount_frames.cmake; the command registry
# with command_alias.cmake.
target_sources(test_app PRIVATE tests/mount_origin_names.cpp browser/TimelineWidget.cpp browser/TimelineWidget.hpp
               browser/DependenciesDialog.cpp browser/DependenciesDialog.hpp
               browser/TimelineHistoryList.cpp browser/TimelineHistoryList.hpp browser/FeatureStatus.cpp
               browser/FeatureStatus.hpp browser/DesignFolds.cpp browser/DesignFolds.hpp
               browser/MountRows.cpp browser/MountRows.hpp
               framework/VisibleTextGuard.cpp framework/VisibleTextGuard.hpp framework/InterfaceSize.cpp
               framework/InterfaceSize.hpp framework/Command.cpp framework/Command.hpp
               framework/CommandRegistry.cpp framework/CommandRegistry.hpp)
