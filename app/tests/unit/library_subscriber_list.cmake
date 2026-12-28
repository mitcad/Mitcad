# SPDX-License-Identifier: MIT
# Which components of Pro and Enterprise libraries Insert from Library lists
# (mitcad#7159): by the access level, the check box and MitCad Cloud's
# switch, for libraries on the computer and in the catalog: plain Qt Core
# (CommunityCatalogue.cpp, CloudLibraryData.cpp and PartGroups.cpp are
# cloud_library_data.cmake's, PartFavourites.cpp part_picker_data.cmake's).
target_sources(test_app PRIVATE tests/library_subscriber_list.cpp)
