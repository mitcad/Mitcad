# SPDX-License-Identifier: MIT
# An opt-in build of MitCad's own C++ (the geometry facade, the bridge, the
# application and the tools) with AddressSanitizer, which names a read or
# write of freed memory with the stacks of its use, its free and its
# allocation (mitcad#7809; docs/development.md "A build with
# AddressSanitizer"). MITCAD_ADDRESS_SANITIZER is off by default, and then
# nothing here touches a target. The Rust crates, Qt, OCCT and vcpkg's other
# libraries stay as they are; the memory they take and free is watched too,
# as the sanitizer's allocator serves the whole process.
include_guard(GLOBAL)

# OUT: why this configure cannot have the sanitizer, or empty (also when the
# option is off). A release is never built with it.
function(mitcad_address_sanitizer_problem enabled system compiler shared_core required_devices out)
  set(problem "")
  if(enabled)
    if(system STREQUAL "Windows" OR NOT compiler MATCHES "^(GNU|Clang|AppleClang)$")
      set(problem "it is for GCC and Clang on Linux and macOS, not for ${compiler} on ${system}")
    elseif("CUDA" IN_LIST required_devices)
      set(problem "this is a release configure (MITCAD_RENDER_REQUIRED_DEVICES names CUDA)")
    elseif(shared_core AND NOT compiler STREQUAL "GNU")
      # Clang links the sanitizer into the program alone, so the shared
      # core's link, which allows no undefined symbol, would fail.
      set(problem "with Clang the core cannot be a shared library: add -DMITCAD_SHARED_CORE=OFF")
    endif()
  endif()
  set(${out} "${problem}" PARENT_SCOPE)
endfunction()

# The compile and link options of the folders added after the call. A macro:
# options are the calling directory's.
#
# -fsanitize-recover lets a run go on after a report when it asks for that
# (halt_on_error=0, tools/asan/run.sh), so that one run gives every report.
macro(mitcad_use_address_sanitizer)
  add_compile_options("$<$<COMPILE_LANGUAGE:C,CXX,OBJC,OBJCXX>:-fsanitize=address;-fsanitize-recover=address;-fno-omit-frame-pointer>")
  add_link_options(-fsanitize=address)
  message(STATUS "MitCad's C++ is built with AddressSanitizer (MITCAD_ADDRESS_SANITIZER); not for a release")
endmacro()

# Gives every program built here the sanitizer's settings for MitCad
# (tools/asan/default_options.cpp), also the ones the build itself runs.
# After every add_subdirectory.
function(mitcad_address_sanitizer_defaults)
  _mitcad_directory_targets("${CMAKE_SOURCE_DIR}" targets)
  foreach(target IN LISTS targets)
    get_property(type TARGET "${target}" PROPERTY TYPE)
    if(NOT type STREQUAL "EXECUTABLE")
      continue()
    endif()
    target_sources("${target}" PRIVATE "${CMAKE_SOURCE_DIR}/tools/asan/default_options.cpp")
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
      # The sanitizer's library looks for the function when the program starts.
      target_link_options("${target}" PRIVATE "LINKER:--export-dynamic-symbol=__asan_default_options")
    endif()
  endforeach()
endfunction()
