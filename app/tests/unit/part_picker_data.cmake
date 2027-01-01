# SPDX-License-Identifier: MIT
# The order with stars, the stars' settings, the used parts read from a
# model's answer, the groups' tree and the Supplier filter (mitcad#949), the Units
# filter (mitcad#7713) and the Standards filter (mitcad#7833):
# plain Qt Core and the command context's interface.
# And what an empty list says and the License filter's list (mitcad#7929), and
# what a search asks for in the interface's language (mitcad#7930), and what the
# pickers list where profiles meet (mitcad#8172) and what is said there
# (JunctionParts reads CloudLibraryData.cpp, cloud_library_data.cmake's, and
# ModelMessages.cpp, accepted_overlaps.cmake's).
target_sources(test_app PRIVATE tests/part_picker_data.cpp
               library/EmptyList.cpp library/EmptyList.hpp
               library/JunctionParts.cpp library/JunctionParts.hpp
               library/LicenseChoices.cpp library/LicenseChoices.hpp
               library/PartFavourites.cpp library/PartFavourites.hpp
               library/PartGroups.cpp library/PartGroups.hpp
               library/PartRegions.cpp library/PartRegions.hpp
               library/PartSearch.cpp library/PartSearch.hpp
               library/PartSuppliers.cpp library/PartSuppliers.hpp
               library/PartUnits.cpp library/PartUnits.hpp
               library/UsedParts.cpp library/UsedParts.hpp)
