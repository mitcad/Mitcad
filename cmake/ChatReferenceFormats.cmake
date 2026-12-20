# SPDX-License-Identifier: MIT
# The chat's WebP and PDF references (mitcad#3550, mitcad#5480): Qt PDF
# (the qtpdf module) linked where the Qt the build uses has it, and whether
# that Qt has the WebP image plugin (the qtimageformats module). The setup
# scripts (tools/dev-env/setup-*) install both, so a build configured with
# them is meant to read both: the target gets MITCAD_QT_PDF and
# MITCAD_QT_WEBP_PLUGIN, the app logs them beside what it reads at run time
# ("Chat references: ...; configured: WebP yes, PDF yes"), and the chat UI
# test and the unit test chat_references require "readable" for each the
# build was configured with. A build configured without one of them
# refuses those files with the reason (a Qt without the module still
# builds); the package checks (tools/appimage-test.sh,
# tools/installer-windows-test.ps1, tools/check-bundle-macos.sh) require
# both in every package.
#
#   mitcad_chat_reference_formats(<target>)

include_guard(GLOBAL)

find_package(Qt6 QUIET OPTIONAL_COMPONENTS Pdf)

# The WebP plugin: Qt's CMake target of it (Qt6Gui's plugin files, which the
# qtimageformats module adds), else the plugin file in the Qt's plugins folder.
set(MITCAD_CHAT_WEBP_PLUGIN OFF)
if(TARGET Qt6::QWebpPlugin)
  set(MITCAD_CHAT_WEBP_PLUGIN ON)
elseif(QT6_INSTALL_PREFIX AND QT6_INSTALL_PLUGINS)
  file(GLOB mitcad_chat_webp_files "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_PLUGINS}/imageformats/*qwebp*")
  if(mitcad_chat_webp_files)
    set(MITCAD_CHAT_WEBP_PLUGIN ON)
  endif()
endif()

if(MITCAD_CHAT_WEBP_PLUGIN)
  message(STATUS "Chat references: WebP through Qt's WebP image plugin")
else()
  message(STATUS "Chat references: no WebP plugin in this Qt (the qtimageformats module): WebP files are refused")
endif()
if(TARGET Qt6::Pdf)
  message(STATUS "Chat references: PDF pages through Qt PDF")
else()
  message(STATUS "Chat references: no Qt PDF (the qtpdf module): PDF files are refused with the reason")
endif()

# A build configured while its Qt lacked one of the modules configures again
# by itself once they are added to that Qt (mitcad#5560: setup-user.sh adds
# them to an existing installation; without this an existing build kept
# refusing WebP and PDF until something else made it configure again). The
# folders the modules add files to are configure dependencies, by their
# modification time, only while a module is missing; Qt PDF's search
# (Qt6Pdf_DIR NOTFOUND) and Qt6Gui's plugin files are read again then.
if(NOT MITCAD_CHAT_WEBP_PLUGIN OR NOT TARGET Qt6::Pdf)
  set(mitcad_chat_qt_folders "")
  if(QT6_INSTALL_PREFIX AND QT6_INSTALL_PLUGINS)
    list(APPEND mitcad_chat_qt_folders "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_PLUGINS}/imageformats")
  endif()
  if(Qt6_DIR)
    get_filename_component(mitcad_chat_qt_cmake "${Qt6_DIR}" DIRECTORY)
    list(APPEND mitcad_chat_qt_folders "${mitcad_chat_qt_cmake}" "${mitcad_chat_qt_cmake}/Qt6Gui")
  endif()
  foreach(mitcad_chat_qt_folder IN LISTS mitcad_chat_qt_folders)
    if(IS_DIRECTORY "${mitcad_chat_qt_folder}")
      set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
        "${mitcad_chat_qt_folder}")
    endif()
  endforeach()
endif()

function(mitcad_chat_reference_formats target)
  if(TARGET Qt6::Pdf)
    target_link_libraries(${target} PRIVATE Qt6::Pdf)
    target_compile_definitions(${target} PRIVATE MITCAD_QT_PDF)
  endif()
  if(MITCAD_CHAT_WEBP_PLUGIN)
    target_compile_definitions(${target} PRIVATE MITCAD_QT_WEBP_PLUGIN)
  endif()
endfunction()
