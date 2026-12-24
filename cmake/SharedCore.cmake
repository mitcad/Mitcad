# SPDX-License-Identifier: MIT
# One shared core library for the test programs and mitcad-cli of a Linux
# debug build (mitcad#2042, step 1; docs/development.md "The shared core of
# the Linux debug builds").
#
# Without it every C++ program links its own copy of the Rust library, the
# bridge and the geometry layers. With MITCAD_SHARED_CORE those are linked
# once, into core/libmitcad-core.so, and the programs link that. The
# application stays as it is released: linked statically.
#
# The programs' CMake lists do not change: a program names mitcad_ffi,
# mitcad_geometry, mitcad_geometry_io or mitcad_geometry_analysis as before,
# and mitcad_use_shared_core() (at the end of the top-level CMakeLists.txt)
# puts each library's <name>_shared in its place: the same headers and
# toolkits, with the shared library instead of the archive. So a program that
# uses a library it does not name fails to compile here too, not first in a
# release build.
include_guard(GLOBAL)

# The static libraries whose objects the shared core is made of.
set(MITCAD_CORE_PARTS mitcad_geometry_analysis mitcad_geometry mitcad_geometry_io mitcad_bridge)

# OUT: why this configure cannot have the shared core, or empty (also when
# the option is off). A release is never built with it.
function(mitcad_shared_core_problem enabled system build_type required_devices out)
  set(problem "")
  if(enabled)
    if(NOT system STREQUAL "Linux")
      set(problem "it is for Linux only so far, not ${system}")
    elseif(NOT build_type STREQUAL "Debug")
      set(problem "it is for debug builds, not for the build type '${build_type}'")
    elseif("CUDA" IN_LIST required_devices)
      set(problem "this is a release configure (MITCAD_RENDER_REQUIRED_DEVICES names CUDA)")
    endif()
  endif()
  set(${out} "${problem}" PARENT_SCOPE)
endfunction()

# The link libraries LINKS (a LINK_LIBRARIES or INTERFACE_LINK_LIBRARIES
# list) with each of the core's libraries replaced by its <name>_shared, also
# inside $<LINK_ONLY:...>. The Rust archive itself is left out: it is in the
# shared core. Everything else stays, in its place.
function(mitcad_shared_core_links links out)
  set(result "")
  foreach(item IN LISTS links)
    set(name "${item}")
    set(link_only FALSE)
    if(item MATCHES "^\\$<LINK_ONLY:([^<>]+)>$")
      set(name "${CMAKE_MATCH_1}")
      set(link_only TRUE)
    endif()
    if(name STREQUAL "mitcad_ffi-static" OR name STREQUAL "mitcad_ffi_archive")
      continue()
    endif()
    if(name STREQUAL "mitcad_ffi" OR name IN_LIST MITCAD_CORE_PARTS)
      if(link_only)
        list(APPEND result "$<LINK_ONLY:${name}_shared>")
      else()
        list(APPEND result "${name}_shared")
      endif()
    else()
      list(APPEND result "${item}")
    endif()
  endforeach()
  set(${out} "${result}" PARENT_SCOPE)
endfunction()

# Makes the shared library mitcad_core and the <name>_shared targets. Called
# in core/CMakeLists.txt, once the bridge has its links.
function(mitcad_add_shared_core)
  # The parts' objects themselves, so that every function of theirs is in
  # the library; of the Rust archive the linker takes what the bridge calls.
  set(objects "")
  foreach(part IN LISTS MITCAD_CORE_PARTS)
    list(APPEND objects "$<TARGET_OBJECTS:${part}>")
  endforeach()
  add_library(mitcad_core SHARED ${objects})
  set(exports "${PROJECT_SOURCE_DIR}/cmake/shared-core.map")
  set_target_properties(mitcad_core PROPERTIES
    OUTPUT_NAME mitcad-core
    LINKER_LANGUAGE CXX
    AUTOMOC OFF
    LINK_DEPENDS "${exports}")
  # The archives after the objects: for the libraries they need. All they
  # define is there already, so the linker takes nothing from them.
  target_link_libraries(mitcad_core PRIVATE mitcad_ffi ${MITCAD_CORE_PARTS})
  # What the programs see (shared-core.map), a function's calls inside the
  # library bound to itself, and a symbol nobody defines is an error at this
  # link instead of in every program. The C functions of the Rust library
  # that C++ calls without the bridge (core/ffi/src/panic_note.rs) are named:
  # nothing in the library asks the archive for them.
  target_link_options(mitcad_core PRIVATE
    "LINKER:--version-script=${exports}"
    "LINKER:-Bsymbolic-functions"
    "LINKER:-z,defs"
    "LINKER:-u,mitcad_set_panic_sink"
    "LINKER:-u,mitcad_test_panic_note")

  foreach(part IN LISTS MITCAD_CORE_PARTS)
    add_library(${part}_shared INTERFACE)
    # The part's own usage requirements as they are written, not evaluated,
    # so that a program compiles with the same command line either way.
    foreach(property IN ITEMS INCLUDE_DIRECTORIES SYSTEM_INCLUDE_DIRECTORIES COMPILE_DEFINITIONS COMPILE_OPTIONS
                              COMPILE_FEATURES)
      get_property(value TARGET ${part} PROPERTY INTERFACE_${property})
      if(NOT "${value}" STREQUAL "")
        set_property(TARGET ${part}_shared PROPERTY INTERFACE_${property} "${value}")
      endif()
    endforeach()
    get_property(links TARGET ${part} PROPERTY INTERFACE_LINK_LIBRARIES)
    mitcad_shared_core_links("${links}" shared)
    # A private package target found only in the part's own folder
    # (Freetype::Freetype) is the shared library's business.
    set(visible "")
    foreach(item IN LISTS shared)
      if(item MATCHES "^\\$<LINK_ONLY:([^<>]+::[^<>]+)>$" AND NOT TARGET "${CMAKE_MATCH_1}")
        continue()
      endif()
      list(APPEND visible "${item}")
    endforeach()
    set_property(TARGET ${part}_shared PROPERTY INTERFACE_LINK_LIBRARIES mitcad_core ${visible})
  endforeach()
  # The Rust library is used through the bridge's headers.
  add_library(mitcad_ffi_shared INTERFACE)
  target_link_libraries(mitcad_ffi_shared INTERFACE mitcad_bridge_shared)
endfunction()

# Links every program but the application with the shared core. After every
# add_subdirectory and before mitcad_pool_rust_links().
function(mitcad_use_shared_core)
  if(NOT TARGET mitcad_core)
    return()
  endif()
  _mitcad_directory_targets("${CMAKE_SOURCE_DIR}" targets)
  set(count 0)
  foreach(target IN LISTS targets)
    get_property(type TARGET "${target}" PROPERTY TYPE)
    if(NOT type STREQUAL "EXECUTABLE" OR target STREQUAL "mitcad")
      continue()
    endif()
    get_property(links TARGET "${target}" PROPERTY LINK_LIBRARIES)
    mitcad_shared_core_links("${links}" shared)
    if(shared STREQUAL "${links}")
      continue()
    endif()
    set_property(TARGET "${target}" PROPERTY LINK_LIBRARIES "${shared}")
    # The libraries the program names stay its dependencies: they order the
    # bridge's generated headers before its compiles, and the scoped check
    # reads them to know what the program is built from: a test of the
    # geometry does not run again for a change in the Rust crates
    # (tools/ctest-fingerprints.py, SHARED_CORE).
    foreach(part IN LISTS MITCAD_CORE_PARTS)
      if(part IN_LIST links)
        add_dependencies("${target}" ${part})
      endif()
    endforeach()
    if("mitcad_ffi" IN_LIST links)
      add_dependencies("${target}" mitcad_bridge)
    endif()
    # A change inside the core links the core again and not the programs:
    # they find its functions when they start. A changed header compiles, and
    # so links, the programs that include it. Not mitcad-cli: its one short
    # link keeps its file newer than every source it is built from, by which
    # scripts tell a finished build of it.
    if(NOT target STREQUAL "mitcad-cli")
      set_property(TARGET "${target}" PROPERTY LINK_DEPENDS_NO_SHARED ON)
    endif()
    # Two copies of the core in one process would have two states.
    foreach(archive IN LISTS MITCAD_CORE_PARTS ITEMS mitcad_ffi-static)
      _mitcad_links_library("${target}" "${archive}" static_too)
      if(static_too)
        message(FATAL_ERROR "MITCAD_SHARED_CORE: ${target} links the shared core and, through a library of its "
                            "own, the static ${archive}")
      endif()
    endforeach()
    math(EXPR count "${count} + 1")
  endforeach()
  message(STATUS "The shared core: ${count} programs link libmitcad-core.so (MITCAD_SHARED_CORE)")
endfunction()
