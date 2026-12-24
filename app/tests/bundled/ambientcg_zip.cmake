# SPDX-License-Identifier: MIT
# ambientCG's texture sets unpacked with the bridge's zip reader
# (mitcad#6302): a set's zip opened once, however many maps it has, and the
# reader's checks of each file. A fake fetcher, no network. The other
# sources come with TextureSource's registry and makeLibraryTextureSource.
target_sources(test_app_services PRIVATE tests/ambientcg_zip.cpp tests/StoredZip.hpp
  materials/AmbientCgTextureSource.cpp materials/AmbientCgTextureSource.hpp
  materials/FolderTextureSource.cpp materials/FolderTextureSource.hpp
  materials/PolyHavenTextureSource.cpp materials/PolyHavenTextureSource.hpp
  materials/TextureFetcher.cpp materials/TextureFetcher.hpp
  materials/TextureSource.cpp materials/TextureSource.hpp
  materials/TextureUse.cpp materials/TextureUse.hpp
  materials/TextureZip.cpp)
target_link_libraries(test_app_services PRIVATE mitcad_ffi Qt6::Core Qt6::Gui Qt6::Network)
if(APPLE)
  # The folder source's scan runs at utility quality (platform/MacChrome.hpp).
  target_link_libraries(test_app_services PRIVATE mitcad_mac_work)
endif()
add_test(NAME app.ambientcg_zip COMMAND test_app_services ambientcg_zip)
set_tests_properties(app.ambientcg_zip PROPERTIES TIMEOUT 60
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
