# SPDX-License-Identifier: MIT
# The owner file of a design outside projects, the comparison of a design's
# file before Save and the watch of it (mitcad#5170). Autosave's files,
# which have the digest, are in test_app already (autosave.cmake).
target_sources(test_app PRIVATE tests/design_file_lock.cpp files/DesignOwner.cpp files/DesignOwner.hpp
               files/DiskChange.cpp files/DiskChange.hpp files/DesignFileLock.cpp files/DesignFileLock.hpp
               files/DesignFileWatch.cpp files/DesignFileWatch.hpp files/FileWorker.hpp files/LinkWatcher.cpp
               files/LinkWatcher.hpp files/SlicerProcesses.cpp files/SlicerProcesses.hpp)
# The parts mitcad-cli shares (mitcad#5703).
target_sources(test_app PRIVATE files/OpenToRead.cpp files/OpenToRead.hpp files/ProcessStart.cpp
               files/ProcessStart.hpp)
if(UNIX AND NOT APPLE)
  target_link_libraries(test_app PRIVATE X11::xcb) # SlicerProcesses
endif()
