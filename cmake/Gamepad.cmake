# SPDX-License-Identifier: MIT
# SDL 3 (https://www.libsdl.org, zlib licence) in the Windows and macOS
# packages (mitcad#7318), for Test Flight's gamepad: app/platform/Gamepad.cpp
# loads it at run time and nothing links it. On Linux it is the
# distribution's own, so nothing is built or shipped there.
#
# vcpkg builds it as a shared library (vcpkg.json asks for it on Windows and
# macOS only), at the version of the manifest's baseline. The release library
# serves every configuration: MitCad calls it through C functions alone. Its
# licence texts go into the packages with those of the other ports
# (share/sdl3/copyright: licenses\vcpkg on Windows, sdl3-copyright.txt in the
# bundle's Resources/licenses), and the third-party notices name it.
#
# Included by app/CMakeLists.txt after the bundle's rules, so that on macOS
# the library is put in after Qt's deployment, which would not know it.
if(NOT WIN32 AND NOT APPLE)
  return()
endif()

find_package(SDL3 CONFIG REQUIRED)
if(NOT TARGET SDL3::SDL3-shared)
  message(FATAL_ERROR "SDL 3 was built without its shared library, which MitCad loads at run time; "
                      "use a vcpkg triplet with dynamic libraries")
endif()
get_target_property(mitcad_sdl3_library SDL3::SDL3-shared IMPORTED_LOCATION_RELEASE)
if(NOT mitcad_sdl3_library OR NOT EXISTS "${mitcad_sdl3_library}")
  message(FATAL_ERROR "SDL 3's shared library is not where vcpkg says it is: ${mitcad_sdl3_library}")
endif()

# The names gamepadLibraryName() (app/platform/Gamepad.cpp) looks for.
if(WIN32)
  add_custom_command(TARGET mitcad POST_BUILD
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${mitcad_sdl3_library}" "$<TARGET_FILE_DIR:mitcad>/SDL3.dll"
    VERBATIM)
  install(FILES "${mitcad_sdl3_library}" DESTINATION bin RENAME SDL3.dll)
elseif(MITCAD_MACOS_DEPLOY)
  # Only into the installed bundle, which tools/package-macos.sh signs with
  # all it holds: a build folder's bundle has none (MITCAD_TEST_GAMEPAD_LIBRARY
  # names one there).
  install(FILES "${mitcad_sdl3_library}"
    DESTINATION "${MITCAD_BUNDLE_DIR}/Contents/Frameworks" RENAME libSDL3.0.dylib)
endif()
