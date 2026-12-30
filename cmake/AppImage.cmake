# SPDX-License-Identifier: MIT
# Linux AppImage (mitcad#18): install rules and the target appimage. After a
# build (a release build for a release),
#   cmake --build --preset dev --target appimage
# makes Mitcad-<version>-x86_64.AppImage (on aarch64 Linux
# Mitcad-<version>-aarch64.AppImage) in the build directory: one
# executable file with Mitcad, mitcad-cli, the Qt and OCCT libraries, Qt's
# plugins, the icon, a desktop file and the render worker mitcad-render
# with its libraries, which runs on a Linux desktop
# without anything else installed (packaging/linux/make-appimage.sh, with
# the tools of tools/dev-env/install-appimage-tools.sh).
# docs/development.md#linux-appimage describes it, tools/appimage-test.sh
# tests the result, and docs/updates.md#signing-a-release signs it for the
# automatic updates (the asset linux-x64, on aarch64 linux-arm64).
if(NOT CMAKE_SYSTEM_NAME STREQUAL "Linux")
  return()
endif()
# A build with a user's own OptiX worker (mitcad#1332, cmake/RenderOptix.cmake)
# makes no AppImage: MitCad never ships OptiX.
get_property(mitcad_render_optix GLOBAL PROPERTY MITCAD_RENDER_OPTIX)
if(mitcad_render_optix)
  return()
endif()

include(GNUInstallDirs)

# --- Files ---------------------------------------------------------------

install(TARGETS mitcad mitcad-cli RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
install(TARGETS mitcad-mcp-launcher RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
# Insert > Component from Web's web browser component (mitcad#1579) is not in
# the AppImage: a package of its own, downloaded on first use
# (app/webbrowser/CMakeLists.txt).
# The render worker (docs/rendering.md) next to mitcad, which offers View >
# Rendered when it is there; make-appimage.sh adds its libraries.
install(TARGETS mitcad-render RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
# The GPU devices' kernels (mitcad#50) where the worker looks for them:
# lib/mitcad/cycles/lib beside its bin folder (RenderWorker.cpp).
get_property(mitcad_cycles_kernels GLOBAL PROPERTY MITCAD_CYCLES_KERNELS)
if(mitcad_cycles_kernels)
  install(FILES ${mitcad_cycles_kernels} DESTINATION lib/mitcad/cycles/lib)
endif()
install(FILES "${PROJECT_SOURCE_DIR}/packaging/linux/mitcad.desktop"
  DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
foreach(size 16 24 32 48 64 96 128 256)
  install(FILES "${PROJECT_SOURCE_DIR}/app/branding/png/mitcad-${size}.png"
    DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/${size}x${size}/apps
    RENAME mitcad.png)
endforeach()
# File managers' thumbnails of designs (mitcad#1539): the thumbnailer (Rust,
# no Qt, no OCCT), its freedesktop entry and the .mitcad MIME type. MitCad
# started as the AppImage copies them into the user's data folder
# (app/framework/DesktopEntry.cpp), where file managers look.
install(PROGRAMS "$<TARGET_FILE:mitcad-thumbnailer>" DESTINATION ${CMAKE_INSTALL_BINDIR})
install(FILES "${PROJECT_SOURCE_DIR}/packaging/linux/mitcad.thumbnailer"
  DESTINATION ${CMAKE_INSTALL_DATADIR}/thumbnailers)
install(FILES "${PROJECT_SOURCE_DIR}/packaging/linux/mitcad-mime.xml"
  DESTINATION ${CMAKE_INSTALL_DATADIR}/mime/packages
  RENAME mitcad.xml)

# Mitcad's licence, the notices of what the AppImage bundles, the bundled
# font's licence and the licence text of every vcpkg port.
set(mitcad_doc_dir ${CMAKE_INSTALL_DATADIR}/doc/mitcad)
install(FILES "${PROJECT_SOURCE_DIR}/LICENSE"
              "${PROJECT_SOURCE_DIR}/packaging/linux/THIRD-PARTY-NOTICES.txt"
  DESTINATION ${mitcad_doc_dir})
install(FILES "${PROJECT_SOURCE_DIR}/third_party/fonts/droid-sans/LICENSE.txt"
  DESTINATION ${mitcad_doc_dir}/licenses/droid-sans)
install(FILES "${PROJECT_SOURCE_DIR}/third_party/fonts/relief-singleline/OFL.txt"
  DESTINATION ${mitcad_doc_dir}/licenses/relief-singleline)
# The annotations' technical lettering (mitcad#902): a file of its own in
# share/mitcad/fonts, loaded at run time (LGPL-3.0 with the font exception).
if(EXISTS "${PROJECT_SOURCE_DIR}/third_party/fonts/iso-lettering/lettering.ttf")
  install(FILES "${PROJECT_SOURCE_DIR}/third_party/fonts/iso-lettering/lettering.ttf"
    DESTINATION ${CMAKE_INSTALL_DATADIR}/mitcad/fonts)
  install(FILES "${PROJECT_SOURCE_DIR}/third_party/fonts/iso-lettering/LICENSE.txt"
    DESTINATION ${mitcad_doc_dir}/licenses/iso-lettering)
endif()
# The built-in woods' and panels' textures (mitcad#2186): files in
# share/mitcad/textures, which the model in mitcad and mitcad-cli reads at
# run time (mitcad#2218), so that the AppImage has them once.
install(DIRECTORY "${PROJECT_SOURCE_DIR}/core/model-base/textures/"
  DESTINATION ${CMAKE_INSTALL_DATADIR}/mitcad/textures
  FILES_MATCHING PATTERN "*.jpg")
# The interface languages (mitcad#1460, cmake/Translations.cmake): MitCad's
# catalogues and Qt's own (qtbase_<code>.qm, BSD-3-Clause) in
# share/mitcad/translations, where Language.cpp looks; never the tests'
# pseudo-language.
get_property(mitcad_translation_files GLOBAL PROPERTY MITCAD_TRANSLATION_FILES)
if(mitcad_translation_files)
  install(FILES ${mitcad_translation_files} DESTINATION ${CMAKE_INSTALL_DATADIR}/mitcad/translations)
endif()
# three.js, embedded for the web viewer (app/web/viewer).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/three/LICENSE" DESTINATION ${mitcad_doc_dir}/licenses/three)
# The bundled material dataset (mitcad#1213), compiled into the model as data.
install(FILES "${PROJECT_SOURCE_DIR}/third_party/material-properties/LICENSE"
              "${PROJECT_SOURCE_DIR}/third_party/material-properties/NOTICE"
  DESTINATION ${mitcad_doc_dir}/licenses/material-properties)
# SolidCraft's format upgrade steps, adapted for the .solidcraft import (third_party/solidcraft).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/solidcraft/LICENSE-MIT"
  DESTINATION ${mitcad_doc_dir}/licenses/solidcraft)
# FieldCraft's volume mesher, the simulation studies' (third_party/fieldcraft, mitcad#2630).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/fieldcraft/LICENSE-MIT"
  DESTINATION ${mitcad_doc_dir}/licenses/fieldcraft)
# faer, the simulation's sparse direct solver, and the algorithms it ported (third_party/faer, mitcad#3331).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/faer/LICENSE-MIT"
              "${PROJECT_SOURCE_DIR}/third_party/faer/COPYING.SUITE_SPARSE.AMD.BSD"
              "${PROJECT_SOURCE_DIR}/third_party/faer/COPYING.SUITE_SPARSE.COLAMD.BSD"
              "${PROJECT_SOURCE_DIR}/third_party/faer/COPYING.LAPACK.BSD"
              "${PROJECT_SOURCE_DIR}/third_party/faer/COPYING.EIGEN.MPL2"
  DESTINATION ${mitcad_doc_dir}/licenses/faer)
# CADCraft's drafting store, adapted for the drawings' 2D drafting (third_party/cadcraft, mitcad#4734).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/cadcraft/LICENSE-MIT"
  DESTINATION ${mitcad_doc_dir}/licenses/cadcraft)
# The trained section model of the aerodynamics studies, compiled in as numbers (third_party/airfoil-model, mitcad#6077).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/airfoil-model/LICENSE"
  DESTINATION ${mitcad_doc_dir}/licenses/airfoil-model)
# QtKeychain, linked statically (cmake/Keychain.cmake).
install(FILES "${MITCAD_QTKEYCHAIN_LICENSE}" DESTINATION ${mitcad_doc_dir}/licenses/qtkeychain)
set(mitcad_vcpkg_share "${VCPKG_INSTALLED_DIR}/${VCPKG_TARGET_TRIPLET}/share")
file(GLOB mitcad_vcpkg_copyrights RELATIVE "${mitcad_vcpkg_share}" "${mitcad_vcpkg_share}/*/copyright")
foreach(copyright IN LISTS mitcad_vcpkg_copyrights)
  get_filename_component(port "${copyright}" DIRECTORY)
  install(FILES "${mitcad_vcpkg_share}/${copyright}" DESTINATION ${mitcad_doc_dir}/licenses/vcpkg/${port})
endforeach()

# The licences of the render worker's libraries that do not come from
# vcpkg (tools/dev-env/build-cycles.sh's prefix): Cycles with the licence
# texts of the code it bundles, and Open Image Denoise.
set(mitcad_render_install "${MITCAD_RENDER_DEPS}/install")
install(FILES "${mitcad_render_install}/cycles/LICENSE" DESTINATION ${mitcad_doc_dir}/licenses/cycles)
if(EXISTS "${mitcad_render_install}/cycles/licenses")
  install(DIRECTORY "${mitcad_render_install}/cycles/licenses/" DESTINATION ${mitcad_doc_dir}/licenses/cycles)
endif()
install(FILES "${mitcad_render_install}/oidn/share/doc/OpenImageDenoise/LICENSE.txt"
              "${mitcad_render_install}/oidn/share/doc/OpenImageDenoise/third-party-programs.txt"
  DESTINATION ${mitcad_doc_dir}/licenses/openimagedenoise)

# --- AppImage ------------------------------------------------------------

set(MITCAD_APPIMAGE_TOOLS "$ENV{HOME}/appimage-tools" CACHE PATH
    "linuxdeploy, its Qt plugin, appimagetool and the AppImage runtime (tools/dev-env/install-appimage-tools.sh)")
# The machine's architecture in AppImage's terms: x86_64, or aarch64 on
# Linux on 64-bit ARM (packaging/linux/make-appimage.sh takes the same).
if(CMAKE_SYSTEM_PROCESSOR MATCHES "^(aarch64|arm64)$")
  set(mitcad_appimage_arch aarch64)
else()
  set(mitcad_appimage_arch x86_64)
endif()
set(mitcad_appimage "Mitcad-${MITCAD_VERSION_TEXT}-${mitcad_appimage_arch}.AppImage")
add_custom_target(appimage
  COMMAND "${CMAKE_COMMAND}" -E env
          "CMAKE=${CMAKE_COMMAND}"
          "QMAKE=$<TARGET_FILE:Qt6::qmake>"
          "MITCAD_APPIMAGE_TOOLS=${MITCAD_APPIMAGE_TOOLS}"
          bash "${PROJECT_SOURCE_DIR}/packaging/linux/make-appimage.sh"
          "${CMAKE_BINARY_DIR}" "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/${mitcad_appimage}"
  WORKING_DIRECTORY "${CMAKE_BINARY_DIR}"
  COMMENT "Making ${mitcad_appimage}"
  VERBATIM
  USES_TERMINAL)
add_dependencies(appimage mitcad mitcad-cli mitcad-render mitcad-thumbnailer)

# The AppImage as a user runs it, in ctest: tools/appimage-test.sh checks
# what it bundles, runs it with a clean environment on a hidden display and
# updates it from a local manifest signed with a key made for the test. It
# runs once the appimage target has made this build's AppImage; skipped
# otherwise. Its tapered Extrudes of a reported design (mitcad#2881, when
# the private test files have it) take minutes of the timeout.
if(BUILD_TESTING)
  add_test(NAME app.appimage
    COMMAND bash "${PROJECT_SOURCE_DIR}/tools/appimage-test.sh" --skip-stale
            "${CMAKE_BINARY_DIR}/${mitcad_appimage}" "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-release>")
  set_tests_properties(app.appimage PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 1200)
endif()

# --- System packages (prototype, mitcad#5282) ---------------------------------

# A .deb and an .rpm (docs/linux-packages.md) from the AppDir the appimage
# target left in appimage/AppDir: no second build, so the target depends on
# nothing; run it after appimage. packaging/linux/make-linux-packages.sh
# needs dpkg-dev, and rpmbuild for the .rpm. Wherever the target makes the
# packages, it then checks what they hold, as the ctest app.linux-packages
# does (mitcad#5340): a build that makes them never leaves them unchecked.
add_custom_target(linux-packages
  COMMAND bash "${PROJECT_SOURCE_DIR}/packaging/linux/make-linux-packages.sh"
          --version "${MITCAD_VERSION_TEXT}" "${CMAKE_BINARY_DIR}/appimage/AppDir" "${CMAKE_BINARY_DIR}/linux-packages"
  COMMAND bash "${PROJECT_SOURCE_DIR}/tools/linux-packages-test.sh" --contents-only
          "${CMAKE_BINARY_DIR}/linux-packages"
  WORKING_DIRECTORY "${CMAKE_BINARY_DIR}"
  COMMENT "Making the Linux system packages of ${MITCAD_VERSION_TEXT} from appimage/AppDir"
  VERBATIM
  USES_TERMINAL)
# What they hold (tools/linux-packages-test.sh without its clean systems);
# skipped until the linux-packages target has made this build's packages.
if(BUILD_TESTING)
  add_test(NAME app.linux-packages
    COMMAND bash "${PROJECT_SOURCE_DIR}/tools/linux-packages-test.sh" --skip-stale --contents-only
            "${CMAKE_BINARY_DIR}/linux-packages" "$<TARGET_FILE:mitcad>")
  set_tests_properties(app.linux-packages PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 300)
  # The steps a clean system's container runs, with stand-ins for the package
  # manager and MitCad's programs (mitcad#7025): no package, no container.
  add_test(NAME repo.linux-packages-clean-system
    COMMAND bash "${PROJECT_SOURCE_DIR}/tools/check-linux-packages-clean-system.sh"
            "${CMAKE_BINARY_DIR}/linux-packages-clean-system-self-test")
endif()

# The AppImage's strip step (packaging/linux/strip-elf-files.sh) with
# stand-ins for readelf and strip (mitcad#7769): no AppImage.
if(BUILD_TESTING)
  add_test(NAME repo.strip-elf-files
    COMMAND bash "${PROJECT_SOURCE_DIR}/tools/check-strip-elf-files.sh"
            "${CMAKE_BINARY_DIR}/strip-elf-files-self-test")
  set_tests_properties(repo.strip-elf-files PROPERTIES REQUIRED_FILES
    "${PROJECT_SOURCE_DIR}/packaging/linux/strip-elf-files.sh")
endif()
