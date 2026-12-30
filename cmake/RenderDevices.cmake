# SPDX-License-Identifier: MIT
# The GPU devices of the releases' render worker (mitcad#202, mitcad#7165,
# docs/rendering.md "Release builds"): which ones a release must have, and
# whether a render prefix has what they need at run time. Included by
# cmake/Render.cmake, and by the test tools/render-devices-gate-test.cmake,
# which calls the functions below.

# The devices a configure must find in the prefix, into `out_var`: those of
# `required` (MITCAD_RENDER_REQUIRED_DEVICES) and, when it names CUDA, HIP and
# ONEAPI too. CUDA there is what makes a configure a release's for Linux or
# Windows on x86-64, and those ship all three; a release script that names
# only CUDA cannot lose the others.
function(mitcad_render_release_devices required out_var)
  set(devices ${required})
  if("CUDA" IN_LIST devices)
    foreach(device HIP ONEAPI)
      if(NOT device IN_LIST devices)
        list(APPEND devices ${device})
      endif()
    endforeach()
  endif()
  set(${out_var} "${devices}" PARENT_SCOPE)
endfunction()

# Sets `out_var` to why a prefix with the `devices` (MITCAD_CYCLES_DEVICES),
# the kernel files `kernels` (MITCAD_CYCLES_KERNELS) and oneAPI's libraries
# `oneapi` (MITCAD_CYCLES_ONEAPI_RUNTIME) does not do for the `required`
# devices, else to an empty string. Looks at the names only.
function(mitcad_render_devices_problem devices kernels oneapi required out_var)
  set(problem "")
  list(JOIN devices ", " found)
  foreach(device IN LISTS required)
    if(problem STREQUAL "" AND NOT device IN_LIST devices)
      set(problem "has the devices ${found}, without ${device}")
    endif()
  endforeach()
  set(pattern_CUDA "kernel_sm_[0-9]+\\.cubin\\.zst$")
  set(pattern_HIP "kernel_gfx[0-9a-f]+\\.fatbin\\.zst$")
  foreach(device CUDA HIP)
    set(own ${kernels})
    list(FILTER own INCLUDE REGEX "${pattern_${device}}")
    if(problem STREQUAL "" AND device IN_LIST required AND NOT own)
      set(problem "has no ${device} kernels")
    endif()
  endforeach()
  if(problem STREQUAL "" AND "ONEAPI" IN_LIST required)
    foreach(library cycles_kernel_oneapi sycl ur_loader ur_adapter_level_zero)
      set(own ${oneapi})
      list(FILTER own INCLUDE REGEX "/(lib)?${library}[^/]*$")
      if(problem STREQUAL "" AND NOT own)
        set(problem "has no ${library} library for oneAPI")
      endif()
    endforeach()
  endif()
  set(${out_var} "${problem}" PARENT_SCOPE)
endfunction()

# The libraries mitcad-render links for Cycles' oneAPI device, as imported
# targets, into `out_var`: the kernels' library, which has no soname on
# Linux, and the SYCL runtime. The runtime opens its adapters
# (MITCAD_CYCLES_ONEAPI_RUNTIME) by name from its own folder.
function(mitcad_render_oneapi_targets out_var)
  add_library(mitcad_cycles_oneapi_kernels SHARED IMPORTED)
  set_target_properties(mitcad_cycles_oneapi_kernels PROPERTIES
                        IMPORTED_LOCATION "${MITCAD_CYCLES_ONEAPI_KERNELS}" IMPORTED_NO_SONAME TRUE)
  add_library(mitcad_sycl SHARED IMPORTED)
  set_target_properties(mitcad_sycl PROPERTIES IMPORTED_LOCATION "${MITCAD_CYCLES_ONEAPI_SYCL}")
  if(WIN32)
    set_target_properties(mitcad_cycles_oneapi_kernels PROPERTIES
                          IMPORTED_IMPLIB "${MITCAD_CYCLES_ONEAPI_KERNELS_IMPLIB}")
    set_target_properties(mitcad_sycl PROPERTIES IMPORTED_IMPLIB "${MITCAD_CYCLES_ONEAPI_SYCL_IMPLIB}")
  endif()
  set(${out_var} mitcad_cycles_oneapi_kernels mitcad_sycl PARENT_SCOPE)
endfunction()
