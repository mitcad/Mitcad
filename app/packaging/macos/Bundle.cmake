# SPDX-License-Identifier: MIT
# The macOS application bundle (mitcad.app): Info.plist, application icon,
# install rules with Qt's deployment and the licence texts. Included at the
# end of app/CMakeLists.txt, on macOS only.
#
# `cmake --install <build> --prefix <dir>` leaves <dir>/mitcad.app with Qt
# (macdeployqt) and the vcpkg libraries (OCCT, FreeType) inside. Signing, the
# checks and the disk image are tools/package-macos.sh.

# The reverse-DNS identifier of the application and of the .mitcad file type
# (Info.plist.in). It is stored in the Launch Services database and in the
# Keychain's code-signing requirements, and an installed updater accepts only
# its own identifier and org.mitcad.Mitcad (app/update/UpdaterMacos.sh), the
# one this placeholder changes to once earlier versions have a way there.
# The settings have a domain of their own (app/main.cpp), which this must
# never match but for case (mitcad#3940).
set(MITCAD_BUNDLE_ID "fi.nocodo.mitcad" CACHE STRING
  "macOS bundle identifier (CFBundleIdentifier)")
if(MITCAD_3DXWARE_PREVIEW)
  set(MITCAD_BUNDLE_ID "org.mitcad.3dxware-test")
endif()
if(NOT MITCAD_BUNDLE_ID MATCHES "^[A-Za-z0-9.-]+$")
  message(FATAL_ERROR "MITCAD_BUNDLE_ID must be a reverse-DNS name of letters, digits, '.' and '-'")
endif()

option(MITCAD_MACOS_DEPLOY
  "Install mitcad.app with Qt and the other libraries inside (macdeployqt); OFF installs the bare bundle" ON)

# The bundle is named after the executable: mitcad.app/Contents/MacOS/mitcad
# ($<TARGET_FILE:mitcad> in the tests). package-macos.sh renames it Mitcad.app.
set(MITCAD_BUNDLE_EXECUTABLE mitcad)
set(MITCAD_BUNDLE_DIR "${MITCAD_BUNDLE_EXECUTABLE}.app")
set(MITCAD_BUNDLE_ICON_FILE Mitcad)

# LSMinimumSystemVersion should be what the binaries are built for. Set
# CMAKE_OSX_DEPLOYMENT_TARGET before project(), in the preset, so that the
# compiler uses it too; the fallback only covers a configuration without it.
if(CMAKE_OSX_DEPLOYMENT_TARGET)
  set(MITCAD_MACOS_MIN_VERSION "${CMAKE_OSX_DEPLOYMENT_TARGET}")
else()
  set(MITCAD_MACOS_MIN_VERSION "14.4")
  message(STATUS "CMAKE_OSX_DEPLOYMENT_TARGET is not set; Info.plist says "
                 "LSMinimumSystemVersion ${MITCAD_MACOS_MIN_VERSION}")
endif()

# Info.plist: configured here (with @ONLY) rather than left to CMake's own
# pass over MACOSX_BUNDLE_INFO_PLIST, so that the result does not depend on
# which variables are set when the generator runs.
configure_file(packaging/macos/Info.plist.in "${CMAKE_CURRENT_BINARY_DIR}/Info.plist" @ONLY)
if(MITCAD_3DXWARE_PREVIEW)
  # The test bundle must not register file associations alongside MitCad.
  execute_process(COMMAND /usr/libexec/PlistBuddy
    -c "Set :CFBundleName MitCad 3DxWare Test"
    -c "Set :CFBundleDisplayName MitCad 3DxWare Test"
    -c "Delete :CFBundleDocumentTypes"
    -c "Delete :UTExportedTypeDeclarations"
    -c "Delete :UTImportedTypeDeclarations"
    -c "Add :LSEnvironment dict"
    -c "Add :LSEnvironment:MITCAD_NO_UPDATE_CHECK string 1"
    "${CMAKE_CURRENT_BINARY_DIR}/Info.plist" COMMAND_ERROR_IS_FATAL ANY)
endif()

# --- Application icon: shared branding -> Mitcad.icns, at build time ---------
# mitcad-iconset (Qt Gui and Svg) renders the SVG to the PNG sizes of an
# .iconset directory and Apple's iconutil makes the .icns of it.
find_program(MITCAD_ICONUTIL iconutil REQUIRED)
set(MITCAD_ICON_SVG "${CMAKE_CURRENT_SOURCE_DIR}/branding/mitcad.svg")
set(MITCAD_SMALL_ICON_SVG "${CMAKE_CURRENT_SOURCE_DIR}/branding/mitcad-small.svg")
set(MITCAD_ICONSET_DIR "${CMAKE_CURRENT_BINARY_DIR}/${MITCAD_BUNDLE_ICON_FILE}.iconset")
set(MITCAD_ICNS "${CMAKE_CURRENT_BINARY_DIR}/${MITCAD_BUNDLE_ICON_FILE}.icns")

add_executable(mitcad-iconset packaging/icon/make_iconset.cpp)
target_link_libraries(mitcad-iconset PRIVATE Qt6::Gui Qt6::Svg mitcad_warnings)

add_custom_command(
  OUTPUT "${MITCAD_ICNS}"
  COMMAND "${CMAKE_COMMAND}" -E rm -rf "${MITCAD_ICONSET_DIR}"
  COMMAND mitcad-iconset "${MITCAD_ICON_SVG}" "${MITCAD_SMALL_ICON_SVG}" "${MITCAD_ICONSET_DIR}"
  COMMAND "${MITCAD_ICONUTIL}" -c icns "${MITCAD_ICONSET_DIR}" -o "${MITCAD_ICNS}"
  DEPENDS mitcad-iconset "${MITCAD_ICON_SVG}" "${MITCAD_SMALL_ICON_SVG}"
  COMMENT "Rendering the application icon"
  VERBATIM)
set_source_files_properties("${MITCAD_ICNS}" PROPERTIES
  GENERATED TRUE MACOSX_PACKAGE_LOCATION Resources)
target_sources(mitcad PRIVATE "${MITCAD_ICNS}")
# The annotations' technical lettering (mitcad#902): a file of its own in
# Resources/fonts, loaded at run time (LGPL-3.0 with the font exception).
set(mitcad_bundle_lettering "${PROJECT_SOURCE_DIR}/third_party/fonts/iso-lettering/lettering.ttf")
if(EXISTS "${mitcad_bundle_lettering}")
  set_source_files_properties("${mitcad_bundle_lettering}" PROPERTIES MACOSX_PACKAGE_LOCATION Resources/fonts)
  target_sources(mitcad PRIVATE "${mitcad_bundle_lettering}")
endif()

# --- The bundle ------------------------------------------------------------------
set_target_properties(mitcad PROPERTIES
  MACOSX_BUNDLE ON
  MACOSX_BUNDLE_INFO_PLIST "${CMAKE_CURRENT_BINARY_DIR}/Info.plist"
  # Where the installed bundle finds its libraries; macdeployqt puts Qt there
  # and DeployDeps.cmake.in the rest. The build tree keeps its own rpaths.
  INSTALL_RPATH "@executable_path/../Frameworks")
# The post-build signature seals the bundle's Info.plist. A plist-only
# change must relink and sign the application in an existing build tree.
set_property(TARGET mitcad APPEND PROPERTY LINK_DEPENDS
  "${CMAKE_CURRENT_BINARY_DIR}/Info.plist")
# Room for install_name_tool to lengthen rpaths and install names at install
# time (CMake's rpath rewrite, macdeployqt).
target_link_options(mitcad PRIVATE LINKER:-headerpad_max_install_names)

# --- Where the libraries come from ----------------------------------------------
# vcpkg's prefix (<installed>/<triplet>) holds OCCT, FreeType and their
# dependencies, with the licence texts in share/<port>/copyright.
set(MITCAD_DEPS_PREFIX "")
set(mitcad_vcpkg_installed "${VCPKG_INSTALLED_DIR}")
if(NOT mitcad_vcpkg_installed)
  set(mitcad_vcpkg_installed "${_VCPKG_INSTALLED_DIR}") # set by vcpkg's toolchain file
endif()
if(mitcad_vcpkg_installed AND VCPKG_TARGET_TRIPLET
   AND IS_DIRECTORY "${mitcad_vcpkg_installed}/${VCPKG_TARGET_TRIPLET}")
  set(MITCAD_DEPS_PREFIX "${mitcad_vcpkg_installed}/${VCPKG_TARGET_TRIPLET}")
elseif(OpenCASCADE_DIR MATCHES "^(.*)/share/opencascade$")
  set(MITCAD_DEPS_PREFIX "${CMAKE_MATCH_1}")
endif()
if(MITCAD_DEPS_PREFIX)
  set(MITCAD_DEPS_LIB_DIR "${MITCAD_DEPS_PREFIX}/lib")
  set(MITCAD_DEPS_DEBUG_LIB_DIR "${MITCAD_DEPS_PREFIX}/debug/lib")
else()
  set(MITCAD_DEPS_LIB_DIR "")
  set(MITCAD_DEPS_DEBUG_LIB_DIR "")
  message(WARNING "The vcpkg prefix of OpenCASCADE was not found: its libraries are not copied into "
                  "the bundle and its licence texts are not collected")
endif()

# --- Install: the bundle, its libraries, the licence texts ----------------------
install(TARGETS mitcad BUNDLE DESTINATION .)
install(TARGETS mitcad-render RUNTIME DESTINATION "${MITCAD_BUNDLE_DIR}/Contents/MacOS")
install(TARGETS mitcad-render-service RUNTIME DESTINATION
  "${MITCAD_BUNDLE_DIR}/Contents/XPCServices/org.mitcad.renderer.xpc/Contents/MacOS")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/RenderService.plist" DESTINATION
  "${MITCAD_BUNDLE_DIR}/Contents/XPCServices/org.mitcad.renderer.xpc/Contents" RENAME Info.plist)
install(CODE "set(MITCAD_BUILD_RENDER_SERVICE_EXECUTABLE [[$<TARGET_FILE:mitcad-render-service>]])")
install(TARGETS mitcad-updater RUNTIME DESTINATION "${MITCAD_BUNDLE_DIR}/Contents/MacOS")
install(TARGETS mitcad-mcp-launcher RUNTIME DESTINATION "${MITCAD_BUNDLE_DIR}/Contents/MacOS")
install(DIRECTORY "${MITCAD_CYCLES_RUNTIME}/"
        DESTINATION "${MITCAD_BUNDLE_DIR}/Contents/Resources/cycles")
# The CLI target is declared after this directory. Its generated path is
# resolved at generation time; DeployDeps below relocates this copy too.
install(PROGRAMS "$<TARGET_FILE:mitcad-cli>" DESTINATION "${MITCAD_BUNDLE_DIR}/Contents/MacOS")
install(CODE "set(MITCAD_BUILD_CLI_EXECUTABLE [[$<TARGET_FILE:mitcad-cli>]])")
# Save the complete build paths for runtime discovery before install
# rewrites the worker's rpath to the bundle's Frameworks directory.
install(CODE "set(MITCAD_BUILD_RENDER_EXECUTABLE [[$<TARGET_FILE:mitcad-render>]])")
# The built-in woods' and panels' textures (mitcad#2186): files in
# Resources/textures, which the model in mitcad and mitcad-cli
# (Contents/MacOS) reads at run time (mitcad#2218), so that the bundle has
# them once.
install(DIRECTORY "${PROJECT_SOURCE_DIR}/core/model-base/textures/"
  DESTINATION "${MITCAD_BUNDLE_DIR}/Contents/Resources/textures"
  FILES_MATCHING PATTERN "*.jpg")

set(MITCAD_LICENSES_DIR "${MITCAD_BUNDLE_DIR}/Contents/Resources/licenses")

install(FILES "${PROJECT_SOURCE_DIR}/LICENSE"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME Mitcad-LICENSE.txt)
install(FILES "${PROJECT_SOURCE_DIR}/third_party/fonts/droid-sans/LICENSE.txt"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME DroidSans-Apache-2.0.txt)
install(FILES "${PROJECT_SOURCE_DIR}/third_party/fonts/relief-singleline/OFL.txt"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME ReliefSingleLine-OFL-1.1.txt)
# The annotations' lettering (mitcad#902), in Resources/fonts as a file.
if(EXISTS "${PROJECT_SOURCE_DIR}/third_party/fonts/iso-lettering/LICENSE.txt")
  install(FILES "${PROJECT_SOURCE_DIR}/third_party/fonts/iso-lettering/LICENSE.txt"
    DESTINATION "${MITCAD_LICENSES_DIR}" RENAME Lettering-LGPL-3.0.txt)
endif()
# three.js, embedded for the web viewer (app/web/viewer).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/three/LICENSE"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME three.js-MIT.txt)
# The bundled material dataset (mitcad#1213), compiled into the model as data.
install(FILES "${PROJECT_SOURCE_DIR}/third_party/material-properties/LICENSE"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME MaterialData-Apache-2.0.txt)
install(FILES "${PROJECT_SOURCE_DIR}/third_party/material-properties/NOTICE"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME MaterialData-NOTICE.txt)
# SolidCraft's format upgrade steps, adapted for the .solidcraft import (third_party/solidcraft).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/solidcraft/LICENSE-MIT"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME SolidCraft-MIT.txt)
# FieldCraft's volume mesher, the simulation studies' (third_party/fieldcraft, mitcad#2630).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/fieldcraft/LICENSE-MIT"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME FieldCraft-MIT.txt)
# faer, the simulation's sparse direct solver, and the algorithms it ported (third_party/faer, mitcad#3331).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/faer/LICENSE-MIT"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME faer-MIT.txt)
install(FILES "${PROJECT_SOURCE_DIR}/third_party/faer/COPYING.SUITE_SPARSE.AMD.BSD"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME faer-AMD-BSD-3-Clause.txt)
install(FILES "${PROJECT_SOURCE_DIR}/third_party/faer/COPYING.SUITE_SPARSE.COLAMD.BSD"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME faer-COLAMD-BSD-3-Clause.txt)
install(FILES "${PROJECT_SOURCE_DIR}/third_party/faer/COPYING.LAPACK.BSD"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME faer-LAPACK-BSD-3-Clause.txt)
install(FILES "${PROJECT_SOURCE_DIR}/third_party/faer/COPYING.EIGEN.MPL2"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME faer-SVD-MPL-2.0.txt)
# CADCraft's drafting store, adapted for the drawings' 2D drafting (third_party/cadcraft, mitcad#4734).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/cadcraft/LICENSE-MIT"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME CADCraft-MIT.txt)
# The trained section model of the aerodynamics studies, compiled in as numbers (third_party/airfoil-model, mitcad#6077).
install(FILES "${PROJECT_SOURCE_DIR}/third_party/airfoil-model/LICENSE"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME AirfoilModel-MIT.txt)
# QtKeychain, linked statically (cmake/Keychain.cmake).
install(FILES "${MITCAD_QTKEYCHAIN_LICENSE}"
  DESTINATION "${MITCAD_LICENSES_DIR}" RENAME QtKeychain-BSD-3-Clause.txt)

install(FILES "${MITCAD_CYCLES_ROOT}/LICENSE" DESTINATION "${MITCAD_LICENSES_DIR}/cycles")
install(DIRECTORY "${MITCAD_CYCLES_ROOT}/licenses/" DESTINATION "${MITCAD_LICENSES_DIR}/cycles")
install(FILES "${MITCAD_OIDN_ROOT}/share/doc/OpenImageDenoise/LICENSE.txt"
              "${MITCAD_OIDN_ROOT}/share/doc/OpenImageDenoise/third-party-programs.txt"
        DESTINATION "${MITCAD_LICENSES_DIR}/openimagedenoise")
set(MITCAD_RENDER_THIRD_PARTY_NOTES
"The CPU and Metal render worker (mitcad-render, Contents/MacOS):
  Cycles (https://projects.blender.org/blender/cycles): Apache-2.0, linked
  statically into the worker, with Metal runtime sources under
  Contents/Resources/cycles (cycles/LICENSE). MitCad updates its Metal resource
  usage for the deployment target, exposes denoiser selection for diagnostics,
  and ends waits for failed or cancelled Metal pipelines;
  the patches are published in third_party/cycles/.
  Its bundled sky model, atomic operations and mikktspace: Apache-2.0, BSD and
  MIT (cycles/*license*.txt).
  Open Image Denoise (https://github.com/RenderKit/oidn): Apache-2.0, linked
  dynamically, with its CPU/BNNS and Metal devices loaded at run time from Contents/Frameworks
  (openimagedenoise/LICENSE.txt and third-party-programs.txt). MitCad's patch
  preserves the requested deployment target; published in third_party/oidn/.
  The Metal module embeds OIDN's compiled Metal kernels; it needs no separate
  kernel files. Its Metal, MetalPerformanceShaders and MetalPerformanceShadersGraph
  dependencies, and CPU/BNNS's Accelerate dependency, are system frameworks.
  Embree, oneTBB, OpenImageIO: Apache-2.0. OpenColorIO, OpenEXR, Imath, libtiff,
  libjpeg-turbo and zstd: BSD-style. pugixml, cgltf, sse2neon and yaml-cpp: MIT.
  minizip-ng and zlib: zlib-style. OpenSSL: Apache-2.0. Library licence texts
  are collected below from vcpkg; sse2neon and cgltf are compiled headers.
  ISPC (BSD-3-Clause) is a build tool only and is not shipped. Metal uses
  Apple's system frameworks; those frameworks are not distributed here.
  Open Image Denoise retains CPU/BNNS fallback; other GPU backends are disabled.

")
# The Intel Mac build (x86_64, mitcad#2994) has the CPU devices only: no Metal,
# no BNNS and no sse2neon in it, which its notes say instead of the above.
if(CMAKE_OSX_ARCHITECTURES STREQUAL "x86_64"
   OR (NOT CMAKE_OSX_ARCHITECTURES AND CMAKE_HOST_SYSTEM_PROCESSOR STREQUAL "x86_64"))
  set(MITCAD_RENDER_THIRD_PARTY_NOTES
"The CPU render worker of the Intel Mac build (mitcad-render, Contents/MacOS):
  Cycles (https://projects.blender.org/blender/cycles): Apache-2.0, linked
  statically into the worker with its CPU device only (cycles/LICENSE); its
  kernel sources under Contents/Resources/cycles come along unused. MitCad's
  patches are published in third_party/cycles/.
  Its bundled sky model, atomic operations and mikktspace: Apache-2.0, BSD and
  MIT (cycles/*license*.txt).
  Open Image Denoise (https://github.com/RenderKit/oidn): Apache-2.0, linked
  dynamically, with its CPU device loaded at run time from Contents/Frameworks
  (openimagedenoise/LICENSE.txt and third-party-programs.txt). MitCad's patch
  preserves the requested deployment target; published in third_party/oidn/.
  Embree, oneTBB, OpenImageIO: Apache-2.0. OpenColorIO, OpenEXR, Imath, libtiff,
  libjpeg-turbo and zstd: BSD-style. pugixml, cgltf and yaml-cpp: MIT.
  minizip-ng and zlib: zlib-style. OpenSSL: Apache-2.0. Library licence texts
  are collected below from vcpkg; cgltf is a compiled header.
  ISPC (BSD-3-Clause) is a build tool only and is not shipped. No GPU backend
  is built.

")
endif()

# The HEIF decoder of image references (mitcad#850), in builds with
# MITCAD_HEIF.
set(MITCAD_HEIF_THIRD_PARTY_NOTES "")
if(MITCAD_HEIF)
  set(MITCAD_HEIF_THIRD_PARTY_NOTES
"libheif and libde265, which decode the HEIF/HEIC images of image references: GNU
  LGPL-3.0 or later, linked dynamically (libheif and libde265 dylibs in
  Contents/Frameworks; the app links libheif, which links libde265), decoding only,
  no encoder built; both can be replaced with interface-compatible builds. The
  texts, with the GNU GPL the LGPL builds on: libheif-copyright.txt and
  libde265-copyright.txt. Source code: https://github.com/strukturag/libheif and
  https://github.com/strukturag/libde265 at the release tags of the versions
  vcpkg's ports name, built unchanged but for the ports' build patches (vcpkg's
  commit is vcpkg.json's builtin-baseline in MitCad's source).
")
endif()

# What vcpkg installed has its licence texts in share/<port>/copyright: OCCT
# (LGPL-2.1 with the OCCT exception), FreeType (the FreeType Licence or the
# GPL, see the notice below) and what they depend on. Helper ports are no
# libraries.
set(MITCAD_THIRD_PARTY_NOTES "")
if(MITCAD_DEPS_PREFIX)
  file(GLOB mitcad_copyrights "${MITCAD_DEPS_PREFIX}/share/*/copyright")
  foreach(mitcad_copyright IN LISTS mitcad_copyrights)
    get_filename_component(mitcad_port "${mitcad_copyright}" DIRECTORY)
    get_filename_component(mitcad_port "${mitcad_port}" NAME)
    if(mitcad_port MATCHES "^vcpkg-")
      continue()
    endif()
    install(FILES "${mitcad_copyright}"
      DESTINATION "${MITCAD_LICENSES_DIR}" RENAME "${mitcad_port}-copyright.txt")
    string(APPEND MITCAD_THIRD_PARTY_NOTES "  ${mitcad_port}: ${mitcad_port}-copyright.txt\n")
  endforeach()
endif()

# Qt's licence texts: where a Qt installation keeps them varies (the online
# installer has a Licenses directory, aqtinstall's trees have none).
set(mitcad_qt_license_files "")
if(QT6_INSTALL_PREFIX)
  file(GLOB mitcad_qt_license_files
    "${QT6_INSTALL_PREFIX}/LICENSE*" "${QT6_INSTALL_PREFIX}/Licenses/*"
    "${QT6_INSTALL_PREFIX}/../../Licenses/*")
endif()
foreach(mitcad_qt_license IN LISTS mitcad_qt_license_files)
  if(NOT IS_DIRECTORY "${mitcad_qt_license}")
    get_filename_component(mitcad_qt_name "${mitcad_qt_license}" NAME)
    install(FILES "${mitcad_qt_license}"
      DESTINATION "${MITCAD_LICENSES_DIR}" RENAME "Qt-${mitcad_qt_name}")
  endif()
endforeach()

file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/THIRD-PARTY-NOTICES.txt"
"MitCad is distributed under the MIT licence (Mitcad-LICENSE.txt). The application
bundle contains these third-party components, which are used under the licences
below; the texts the packages ship are in this directory.

Qt ${Qt6_VERSION}: GNU LGPL-3.0, linked dynamically (the QtCore, QtGui, ... frameworks
  in Contents/Frameworks). The licence text is https://www.gnu.org/licenses/lgpl-3.0.txt and the source code is available from
  https://download.qt.io/ and https://www.qt.io/ (Qt-* files here, if the Qt
  installation had them).
Qt PDF and Qt's WebP image plugin (QtPdf.framework, PlugIns/imageformats/libqwebp.dylib):
  GNU LGPL-3.0 as Qt, linked dynamically; they read the PDF and WebP files attached in
  the chat. Qt PDF contains PDFium (BSD-3-Clause, Copyright The PDFium Authors) and the
  libraries PDFium builds on, under their own permissive licences listed in Qt PDF's
  documentation; the WebP plugin contains libwebp (BSD-3-Clause, Copyright Google Inc.).
Qt's translations (Contents/Resources/translations/qtbase_*.qm): BSD-3-Clause
  (Qt's translations module, qttranslations), shipped unchanged as Qt builds
  them; the texts of Qt's standard dialogs and buttons in MitCad's interface
  languages.
The web browser of Insert > Component from Web (the Chromium Embedded Framework and
  Chromium) is not in this bundle: MitCad downloads it on first use as a package of its
  own, which carries its own third-party notices.
Open CASCADE Technology ${OpenCASCADE_VERSION}: GNU LGPL-2.1 with the Open CASCADE exception,
  linked dynamically (libTK*.dylib in Contents/Frameworks); source code at
  https://dev.opencascade.org/ . With changes of MitCad's that speed up
  booleans, the face merge after them and the shape checker on faces with many
  edges, that let fillets run over faces narrower than they are, that fix
  other failures and crashes of the fillet, and that make an allocation that
  fails throw instead of crashing; the patches are in MitCad's source code
  (third_party/vcpkg-ports/opencascade).
${MITCAD_HEIF_THIRD_PARTY_NOTES}FreeType: used under the FreeType Licence (FTL), not the GPL, which the package
  offers as an alternative.
Droid Sans (the font of sketch texts and of the text of title block SVG images, embedded):
  Apache-2.0 (DroidSans-Apache-2.0.txt).
The ISO 3098 type B style technical lettering font of Zefram Cochrane and its contributors
  (https://github.com/hikikomori82), the annotations' lettering, a file of its own in
  Resources/fonts loaded at run time, not linked in: offered under GPL-3.0, GPL-2.0 or
  LGPL-3.0, each with a font exception; used under LGPL-3.0 with the font exception
  (Lettering-LGPL-3.0.txt, with its name and source). Copyright 2015-2023 Zefram Cochrane.
three.js r170 (https://threejs.org/), embedded, and in every web page that Export > Web
  page and the project's web viewer write: MIT, Copyright 2010-2024 three.js authors
  (three.js-MIT.txt); the pages carry the licence text with it.
the material-properties dataset (https://github.com/KittyCAD/material-properties), the bundled
  material dataset, compiled into the model as data: Apache-2.0, its contributors
  (MaterialData-Apache-2.0.txt; MaterialData-NOTICE.txt says how it was converted).
QtKeychain ${MITCAD_QTKEYCHAIN_VERSION} (https://github.com/frankosterfeld/qtkeychain), the live updates'
  credentials in the macOS Keychain: BSD-3-Clause, Copyright (C) 2011-2015 Frank
  Osterfeld and its contributors, linked statically into the mitcad executable
  (QtKeychain-BSD-3-Clause.txt).
SDL 3 (https://www.libsdl.org/), which reads the gamepads of Test Flight (libSDL3.0.dylib
  in Contents/Frameworks): zlib licence, Copyright (C) 1997-2026 Sam Lantinga; its code
  also holds parts under the MIT, BSD-3-Clause and Apache-2.0 licences
  (sdl3-copyright.txt). Built by vcpkg's port sdl3, loaded at run time.
SolidCraft (https://github.com/tangency-labs/solidcraft), the design file format's upgrade
  steps adapted for the .solidcraft import: MIT or Apache-2.0, used under MIT, Copyright
  (c) 2026 SolidCraft contributors (SolidCraft-MIT.txt).
FieldCraft (https://github.com/tangency-labs/fieldcraft), the volume mesher of simulation
  studies (its crates fieldcraft-mesh, fieldcraft-model and fieldcraft-parallel): MIT or
  Apache-2.0, used under MIT, Copyright (c) 2026 FieldCraft contributors (FieldCraft-MIT.txt).
faer (https://codeberg.org/sarah-quinones/faer), the simulation's sparse direct solver: MIT,
  Copyright (c) 2026 sarah quinones el kazdadi (faer-MIT.txt); with its port of SuiteSparse's
  AMD ordering (BSD-3-Clause, faer-AMD-BSD-3-Clause.txt) and the licences of the other
  algorithms it ported, which MitCad does not call (faer-COLAMD-BSD-3-Clause.txt,
  faer-LAPACK-BSD-3-Clause.txt, faer-SVD-MPL-2.0.txt).
CADCraft (https://github.com/storytold/cadcraft), its drafting store adapted for the drawings'
  2D drafting: MIT or Apache-2.0, used under MIT, Copyright (c) 2026 ArtCraft Team and the
  CADCraft contributors (CADCraft-MIT.txt).
${MITCAD_RENDER_THIRD_PARTY_NOTES}The vcpkg ports that make the libraries above (licence text per port):
${MITCAD_THIRD_PARTY_NOTES}
The Rust crates in MitCad's core are under MIT, Apache-2.0 and similar licences
(checked with cargo-deny); their texts are not collected here yet. Among them the
TLS of live updates (connections to an MQTT broker): rustls (Apache-2.0, ISC or
MIT), rustls-webpki and untrusted (ISC, Copyright 2015 Brian Smith), and ring (ISC,
Copyright 2015-2025 Brian Smith, with code from BoringSSL under the Apache License
2.0 and the ISC licence, and from fiat-crypto under the MIT licence). The
simulation's GPU backend (mitcad#3282): wgpu, wgpu-core, wgpu-hal, wgpu-types, naga
and their helper crates (MIT or Apache-2.0, Copyright the gfx-rs developers), with
the objc2 crates (Metal: objc2, objc2-encode, objc2-foundation and block2 under MIT,
objc2-metal, objc2-quartz-core, objc2-core-foundation, objc2-core-graphics,
objc2-io-surface and dispatch2 under Zlib, Apache-2.0 or MIT), raw-window-metal,
raw-window-handle, profiling, bit-set, bit-vec, rustc-hash, static_assertions,
document-features and litrs (MIT or Apache-2.0), spirv (Apache-2.0), ordered-float
and cfg_aliases (MIT).
")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/THIRD-PARTY-NOTICES.txt"
  DESTINATION "${MITCAD_LICENSES_DIR}")

# --- Install: the libraries inside the bundle -----------------------------------
if(MITCAD_MACOS_DEPLOY)
  # The non-Qt libraries first (DeployDeps.cmake.in), then Qt (macdeployqt:
  # frameworks, plug-ins, qt.conf). Install rules run in this order.
  if(MITCAD_DEPS_LIB_DIR)
    configure_file(packaging/macos/DeployDeps.cmake.in
      "${CMAKE_CURRENT_BINARY_DIR}/mitcad_deploy_deps.cmake" @ONLY)
    # The script reads the build tree's executable (see there).
    install(CODE "set(MITCAD_BUILD_EXECUTABLE [[$<TARGET_FILE:mitcad>]])")
    install(SCRIPT "${CMAKE_CURRENT_BINARY_DIR}/mitcad_deploy_deps.cmake")
  endif()

  # qt_generate_deploy_app_script (Qt 6.3, DEPLOY_TOOL_OPTIONS 6.5) writes a
  # script that runs macdeployqt on <target>.app in the install prefix. The
  # app has to be installed with BUNDLE DESTINATION . for that. The
  # -libpath options tell macdeployqt where the libraries are that the
  # installed binary no longer finds by rpath (Qt's own, vcpkg's); the
  # script puts the options in its call unquoted, so none of these paths may
  # contain spaces.
  set(mitcad_deploy_options "")
  if(MITCAD_DEPS_LIB_DIR AND IS_DIRECTORY "${MITCAD_DEPS_LIB_DIR}")
    list(APPEND mitcad_deploy_options "-libpath=${MITCAD_DEPS_LIB_DIR}")
  endif()
  if(MITCAD_DEPS_DEBUG_LIB_DIR AND IS_DIRECTORY "${MITCAD_DEPS_DEBUG_LIB_DIR}")
    list(APPEND mitcad_deploy_options "$<$<CONFIG:Debug>:-libpath=${MITCAD_DEPS_DEBUG_LIB_DIR}>")
  endif()
  if(QT6_INSTALL_PREFIX AND IS_DIRECTORY "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_LIBS}")
    list(APPEND mitcad_deploy_options "-libpath=${QT6_INSTALL_PREFIX}/${QT6_INSTALL_LIBS}")
  endif()
  list(APPEND mitcad_deploy_options "-libpath=${MITCAD_OIDN_ROOT}/lib")
  # Qt turns each additional binary into macdeployqt's -executable option,
  # including both runtime-loaded OIDN modules, and rewrites Qt references.
  # Paths here are relative to the install prefix, macdeployqt's cwd.
  set(mitcad_render_deploy_modules "")
  foreach(mitcad_oidn_module IN LISTS MITCAD_OIDN_MODULES)
    get_filename_component(mitcad_module_name "${mitcad_oidn_module}" NAME)
    string(APPEND mitcad_render_deploy_modules
      " \"${MITCAD_BUNDLE_DIR}/Contents/Frameworks/${mitcad_module_name}\"")
  endforeach()
  set(mitcad_render_deploy_options "")
  foreach(mitcad_deploy_option IN LISTS mitcad_deploy_options)
    string(APPEND mitcad_render_deploy_options " \"${mitcad_deploy_option}\"")
  endforeach()
  qt_generate_deploy_script(
    TARGET mitcad
    OUTPUT_SCRIPT MITCAD_QT_DEPLOY_SCRIPT
    CONTENT "qt_deploy_runtime_dependencies(
      EXECUTABLE \"${MITCAD_BUNDLE_DIR}\"
      ADDITIONAL_EXECUTABLES \"${MITCAD_BUNDLE_DIR}/Contents/MacOS/$<TARGET_FILE_NAME:mitcad-render>\"
                            \"${MITCAD_BUNDLE_DIR}/Contents/XPCServices/org.mitcad.renderer.xpc/Contents/MacOS/$<TARGET_FILE_NAME:mitcad-render-service>\"
                            \"${MITCAD_BUNDLE_DIR}/Contents/MacOS/$<TARGET_FILE_NAME:mitcad-cli>\"
      ADDITIONAL_LIBRARIES ${mitcad_render_deploy_modules}
      DEPLOY_TOOL_OPTIONS ${mitcad_render_deploy_options})")
  install(SCRIPT "${MITCAD_QT_DEPLOY_SCRIPT}")
endif()
