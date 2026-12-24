# SPDX-License-Identifier: MIT
# The settings' round trip, with and without the key, and a Community
# library's address, which is no source (mitcad#6099): plain Qt Core.
target_sources(test_app PRIVATE tests/library_settings.cpp files/LibrarySettings.cpp files/Libraries.hpp
  cloud/CloudLibraryData.cpp cloud/CloudLibraryData.hpp cloud/CloudService.cpp cloud/CloudService.hpp
  cloud/CloudServiceAddress.cpp)
