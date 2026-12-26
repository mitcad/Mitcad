# SPDX-License-Identifier: MIT
# The linker's ad hoc signature on an Intel Mac (mitcad#6949, GitHub
# mitcad/Mitcad#1982; docs/development.md "macOS on Intel (x86_64)").
#
# Apple's linker signs an arm64 executable ad hoc by itself, an x86_64 one
# only on request. The build signs its bundles after linking (the
# application, the renderer's XPC service, the Quick Look extension, the
# test bundles), and codesign refuses to seal a bundle around a helper that
# has no signature: "code object is not signed at all". So an x86_64 build
# asks for the signature, for every target; an arm64 build's link commands
# stay as they are.
include_guard(GLOBAL)

# OUT: the link option a macOS build for ARCHITECTURES
# (CMAKE_OSX_ARCHITECTURES) needs, or empty. Without architectures the build
# is for the Mac it runs on, HOST_PROCESSOR (CMAKE_HOST_SYSTEM_PROCESSOR).
function(mitcad_macos_signature_link_option architectures host_processor out)
  set(option "")
  if(architectures STREQUAL "x86_64" OR (NOT architectures AND host_processor STREQUAL "x86_64"))
    set(option "LINKER:-adhoc_codesign")
  endif()
  set(${out} "${option}" PARENT_SCOPE)
endfunction()
