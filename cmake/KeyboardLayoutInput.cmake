# SPDX-License-Identifier: MIT
# The system's own keyboard layouts read and typed by the UI tests
# (mitcad#5001, app/platform/KeyboardLayoutInput.hpp): this platform's source
# and what it links, for the app (the driver step key-layout) and the unit
# test keyboard_layout_input. mitcad_keyboard_layout_input(<target>) adds
# them to a target of app/. X11 and Wayland read the system's XKB data
# with xkbcommon (MIT, the library Qt's own X11 and Wayland key handling
# links; listed in packaging/linux/THIRD-PARTY-NOTICES.txt with the build
# system's libraries); without it the step says so and the unit test is
# skipped.
include_guard(GLOBAL)

if(UNIX AND NOT APPLE)
  find_package(PkgConfig QUIET)
  if(PkgConfig_FOUND)
    pkg_check_modules(MITCAD_XKBCOMMON QUIET IMPORTED_TARGET xkbcommon)
  endif()
  if(NOT MITCAD_XKBCOMMON_FOUND)
    message(STATUS "xkbcommon not found: the UI tests' key-layout step reads no system keyboard layouts")
  endif()
endif()

function(mitcad_keyboard_layout_input target)
  target_sources(${target} PRIVATE platform/KeyboardLayoutInput.hpp)
  if(WIN32)
    target_sources(${target} PRIVATE platform/windows/KeyboardLayoutWindows.cpp)
    # The layouts' files are found through the registry where the window
    # station has no layouts (KeyboardLayoutWindows.cpp).
    target_link_libraries(${target} PRIVATE advapi32)
  elseif(APPLE)
    target_sources(${target} PRIVATE platform/macos/KeyboardLayoutMac.mm)
    set_source_files_properties(platform/macos/KeyboardLayoutMac.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
    target_link_libraries(${target} PRIVATE "-framework AppKit" "-framework Carbon")
  else()
    target_sources(${target} PRIVATE platform/unix/KeyboardLayoutXkb.cpp)
    if(MITCAD_XKBCOMMON_FOUND)
      target_link_libraries(${target} PRIVATE PkgConfig::MITCAD_XKBCOMMON)
      set_source_files_properties(platform/unix/KeyboardLayoutXkb.cpp PROPERTIES COMPILE_DEFINITIONS MITCAD_XKBCOMMON=1)
    endif()
  endif()
endfunction()
