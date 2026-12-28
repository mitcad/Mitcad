# SPDX-License-Identifier: MIT
# Linux builds: the links of the programs that take the Rust static library
# (libmitcad_ffi.a) run in a Ninja job pool of their own, a few at a time
# (mitcad#1441, mitcad#7109).
#
# All of them (14 programs) become ready at once, the moment the library is
# built, and each link with GNU ld holds much memory:
# - a debug build: about 1.5 GB (the application's about 3 GB). Under a
#   memory limit with MemoryHigh (a systemd scope or slice), more links than
#   fit were not killed but throttled: each ld stayed in the kernel's
#   reclaim for over an hour and the build never finished. Three at once.
# - a release build (RelWithDebInfo): about 4.5 GB. Eight at once took
#   33 GB beside the check script's tests, and the kernel killed one at the
#   jobs' limit of 36 GB. Two at once: 9 GB, a quarter of that limit; the
#   rest is for the compiles that go on beside them and for the tests.
# The pool bounds the links' memory to MITCAD_RUST_LINK_JOBS of them; the
# other targets' links and the compiles keep the build's parallelism (Ninja
# starts them while a link waits for the pool). Windows and macOS are
# unchanged.
include_guard(GLOBAL)

set(MITCAD_RUST_LINK_JOBS "" CACHE STRING
  "Links of programs with the Rust library at once in Linux builds (empty: 3 in a debug build, 2 in others; 0: no pool)")

# OUT: how many links with the Rust library run at once in this configure;
# 0: no pool. REQUESTED is MITCAD_RUST_LINK_JOBS.
function(mitcad_rust_link_jobs system generator build_type requested out)
  if(NOT system STREQUAL "Linux" OR NOT generator MATCHES "Ninja")
    set(jobs 0)
  elseif(NOT requested STREQUAL "")
    set(jobs "${requested}")
  elseif(build_type STREQUAL "Debug")
    set(jobs 3)
  else()
    set(jobs 2)
  endif()
  set(${out} "${jobs}" PARENT_SCOPE)
endfunction()

# Every buildsystem target of DIR and its subdirectories.
function(_mitcad_directory_targets dir out)
  get_property(targets DIRECTORY "${dir}" PROPERTY BUILDSYSTEM_TARGETS)
  get_property(subdirectories DIRECTORY "${dir}" PROPERTY SUBDIRECTORIES)
  foreach(subdirectory IN LISTS subdirectories)
    _mitcad_directory_targets("${subdirectory}" sub_targets)
    list(APPEND targets ${sub_targets})
  endforeach()
  set(${out} ${targets} PARENT_SCOPE)
endfunction()

# TRUE in OUT when TARGET links the Rust static library LIBRARY, directly or
# through the targets it links (their link interfaces).
function(_mitcad_links_library target library out)
  set(seen "")
  set(queue "${target}")
  set(found FALSE)
  while(queue)
    list(POP_FRONT queue item)
    # $<LINK_ONLY:x> names x; other generator expressions are skipped.
    if(item MATCHES "^\\$<LINK_ONLY:([^>]+)>$")
      set(item "${CMAKE_MATCH_1}")
    endif()
    if(item IN_LIST seen OR NOT TARGET "${item}")
      continue()
    endif()
    list(APPEND seen "${item}")
    get_property(aliased TARGET "${item}" PROPERTY ALIASED_TARGET)
    if(aliased)
      set(item "${aliased}")
    endif()
    if(item STREQUAL library)
      set(found TRUE)
      break()
    endif()
    get_property(imported TARGET "${item}" PROPERTY IMPORTED)
    get_property(type TARGET "${item}" PROPERTY TYPE)
    # What a shared library linked into itself (the shared core of
    # cmake/SharedCore.cmake) is not linked again by the programs over it.
    if(NOT imported AND NOT type STREQUAL "INTERFACE_LIBRARY"
       AND (item STREQUAL target OR NOT type STREQUAL "SHARED_LIBRARY"))
      get_property(links TARGET "${item}" PROPERTY LINK_LIBRARIES)
      list(APPEND queue ${links})
    endif()
    get_property(interface_links TARGET "${item}" PROPERTY INTERFACE_LINK_LIBRARIES)
    list(APPEND queue ${interface_links})
  endwhile()
  set(${out} ${found} PARENT_SCOPE)
endfunction()

# Call after every add_subdirectory: puts the link of each executable and
# shared library that links the Rust library into the pool.
function(mitcad_pool_rust_links)
  if(NOT TARGET mitcad_ffi-static)
    return()
  endif()
  mitcad_rust_link_jobs("${CMAKE_SYSTEM_NAME}" "${CMAKE_GENERATOR}" "${CMAKE_BUILD_TYPE}"
                        "${MITCAD_RUST_LINK_JOBS}" jobs)
  if(NOT jobs MATCHES "^[0-9]+$")
    message(FATAL_ERROR "MITCAD_RUST_LINK_JOBS must be a number, not '${jobs}'")
  endif()
  if(jobs EQUAL 0)
    return()
  endif()
  set_property(GLOBAL APPEND PROPERTY JOB_POOLS mitcad_rust_link=${jobs})
  _mitcad_directory_targets("${CMAKE_SOURCE_DIR}" targets)
  # Linked by its file since 2.12.2026 when the programs link with mold
  # (core/CMakeLists.txt, MITCAD_RUST_LINK_ONLY): then through this target.
  set(rust_library mitcad_ffi-static)
  if(TARGET mitcad_ffi_archive)
    set(rust_library mitcad_ffi_archive)
  endif()
  set(pooled 0)
  foreach(target IN LISTS targets)
    get_property(type TARGET "${target}" PROPERTY TYPE)
    if(NOT type MATCHES "^(EXECUTABLE|SHARED_LIBRARY|MODULE_LIBRARY)$")
      continue()
    endif()
    _mitcad_links_library("${target}" "${rust_library}" links)
    if(links)
      set_property(TARGET "${target}" PROPERTY JOB_POOL_LINK mitcad_rust_link)
      math(EXPR pooled "${pooled} + 1")
    endif()
  endforeach()
  message(STATUS "Links with the Rust library: ${pooled} programs, ${jobs} at once (MITCAD_RUST_LINK_JOBS)")
endfunction()
