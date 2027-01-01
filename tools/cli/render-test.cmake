# SPDX-License-Identifier: MIT
# mitcad-cli render (mitcad#48): the test design (tools/cli/tests/
# render_scene.json) rendered by the render worker in every format, and the
# image files checked: PNG's size, bit depth and alpha from its header, a
# transparent PNG's alpha that is not empty (larger than an empty one),
# JPEG's and OpenEXR's signatures; an unknown view fails; the render
# devices, a missing one's fallback to the CPU, and a GPU type whose driver
# crashes or hangs while its devices are listed.
#   cmake -DCLI=<mitcad-cli> -DWORKER=<mitcad-render> -DSCRIPT=<render_scene.json> -DWORK=<dir> -P render-test.cmake

# The project's policies in script mode: without them CMake 3.x leaves
# CMP0057 unset and if(... IN_LIST ...) below is an error.
cmake_minimum_required(VERSION 3.24)

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

function(run)
  execute_process(COMMAND ${ARGN} RESULT_VARIABLE result OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT result EQUAL 0)
    message(FATAL_ERROR "failed (${result}): ${ARGN}\n${out}\n${err}")
  endif()
  message(STATUS "${out}")
endfunction()

# png_header file width height depth colour: checks a PNG's IHDR (colour 2:
# RGB, 6: RGBA).
function(png_header file width height depth colour)
  file(READ "${file}" hex LIMIT 26 HEX)
  string(SUBSTRING "${hex}" 0 16 signature)
  string(SUBSTRING "${hex}" 32 8 w)
  string(SUBSTRING "${hex}" 40 8 h)
  string(SUBSTRING "${hex}" 48 2 d)
  string(SUBSTRING "${hex}" 50 2 c)
  math(EXPR w "0x${w}")
  math(EXPR h "0x${h}")
  math(EXPR d "0x${d}")
  math(EXPR c "0x${c}")
  if(NOT signature STREQUAL "89504e470d0a1a0a" OR NOT w EQUAL ${width} OR NOT h EQUAL ${height}
     OR NOT d EQUAL ${depth} OR NOT c EQUAL ${colour})
    message(FATAL_ERROR "${file}: ${signature} ${w} x ${h}, ${d} bits, colour type ${c}; "
                        "expected ${width} x ${height}, ${depth} bits, colour type ${colour}")
  endif()
  message(STATUS "${file}: ${w} x ${h}, ${d} bits, colour type ${c}")
endfunction()

run("${CLI}" run "${SCRIPT}" --save "${WORK}/render.mitcad")
set(render "${CLI}" render "${WORK}/render.mitcad" --worker "${WORKER}")

# The settings' size (320 x 240) and samples (4); a named view.
run(${render} --view Corner -o "${WORK}/corner.png")
png_header("${WORK}/corner.png" 320 240 8 2)
# Options over the settings; a standard view fitted to the bodies.
run(${render} --view iso --size 160x120 --samples 2 --no-denoise -o "${WORK}/iso.png")
png_header("${WORK}/iso.png" 160 120 8 2)
run(${render} --view top --size 120x160 --transparent --format png16 -o "${WORK}/top.png")
png_header("${WORK}/top.png" 120 160 16 6)
# A transparent image with the bodies holds more than an empty one would
# (a few hundred bytes).
file(SIZE "${WORK}/top.png" bytes)
if(bytes LESS 4000)
  message(FATAL_ERROR "top.png: ${bytes} bytes, as if nothing was rendered")
endif()
run(${render} --view front --size 160x120 -o "${WORK}/front.jpg")
file(READ "${WORK}/front.jpg" hex LIMIT 3 HEX)
if(NOT hex STREQUAL "ffd8ff")
  message(FATAL_ERROR "front.jpg is no JPEG: ${hex}")
endif()
run(${render} --size 160x120 -o "${WORK}/home.exr")
file(READ "${WORK}/home.exr" hex LIMIT 4 HEX)
if(NOT hex STREQUAL "762f3101")
  message(FATAL_ERROR "home.exr is no OpenEXR file: ${hex}")
endif()

# A view the design does not have.
execute_process(COMMAND ${render} --view Nowhere -o "${WORK}/none.png" RESULT_VARIABLE result
                ERROR_VARIABLE err)
if(result EQUAL 0 OR NOT err MATCHES "no view 'Nowhere': the design's named views are Corner")
  message(FATAL_ERROR "an unknown view was not refused (${result}): ${err}")
endif()
# The render device (mitcad#50): the worker's devices, the CPU first; a
# device that is not there renders on the CPU with a warning.
execute_process(COMMAND "${CLI}" render --list-devices --worker "${WORKER}" RESULT_VARIABLE result
                OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT result EQUAL 0 OR NOT out MATCHES "^CPU\tCPU\t([^\r\n]+)")
  message(FATAL_ERROR "--list-devices (${result}): ${out}${err}")
endif()
set(cpu_name "${CMAKE_MATCH_1}")
message(STATUS "${out}")
# The build's GPU types (mitcad#5527): the worker's --list-devices names
# them in "gpu_types", the render prefix's devices (DEVICES, comma
# separated) without the CPU in the automatic choice's order, each with
# why this machine has no device of it ("device", "driver" or "kernels"),
# or without a reason when the devices list one of it.
execute_process(COMMAND "${WORKER}" --list-devices RESULT_VARIABLE result OUTPUT_VARIABLE listed ERROR_VARIABLE err)
if(NOT result EQUAL 0)
  message(FATAL_ERROR "mitcad-render --list-devices (${result}): ${listed}${err}")
endif()
string(JSON gpu_count ERROR_VARIABLE json_error LENGTH "${listed}" gpu_types)
if(json_error)
  message(FATAL_ERROR "mitcad-render --list-devices has no gpu_types: ${listed}")
endif()
string(JSON device_count LENGTH "${listed}" devices)
set(told)
if(gpu_count GREATER 0)
  math(EXPR last "${gpu_count} - 1")
  foreach(i RANGE ${last})
    string(JSON type GET "${listed}" gpu_types ${i} type)
    string(JSON missing ERROR_VARIABLE no_reason GET "${listed}" gpu_types ${i} missing)
    set(found FALSE)
    math(EXPR last_device "${device_count} - 1")
    foreach(d RANGE ${last_device})
      string(JSON device_type GET "${listed}" devices ${d} type)
      if(device_type STREQUAL type)
        set(found TRUE)
      endif()
    endforeach()
    if(found AND NOT no_reason)
      message(FATAL_ERROR "${type} has a device but a reason for none (${missing}): ${listed}")
    elseif(NOT found AND (no_reason OR NOT missing MATCHES "^(device|driver|kernels|unsupported)$"))
      message(FATAL_ERROR "${type} has no device and no known reason: ${listed}")
    endif()
    list(APPEND told "${type}")
  endforeach()
endif()
if(DEFINED DEVICES AND NOT DEVICES STREQUAL "")
  string(REPLACE "," ";" devices "${DEVICES}")
  set(expected)
  foreach(type OPTIX CUDA HIP METAL ONEAPI)
    if(type IN_LIST devices)
      list(APPEND expected "${type}")
    endif()
  endforeach()
  if(NOT "${told}" STREQUAL "${expected}")
    message(FATAL_ERROR "gpu_types '${told}', the render prefix's GPU devices '${expected}': ${listed}")
  endif()
endif()
message(STATUS "GPU types: ${told}")
execute_process(COMMAND ${render} --size 80x60 --samples 2 --device NO_SUCH_DEVICE -o "${WORK}/fallback.png"
                RESULT_VARIABLE result OUTPUT_VARIABLE out ERROR_VARIABLE err)
# CPU descriptions can contain parentheses and need not contain "CPU".
# Compare the report with the actual CPU device instead of guessing its name.
string(FIND "${out}" ", on ${cpu_name})" rendered_on_cpu)
if(NOT result EQUAL 0 OR NOT err MATCHES "Warning: There is no render device \"NO_SUCH_DEVICE\"; rendering on the CPU"
   OR NOT out MATCHES "^Rendered " OR rendered_on_cpu LESS 0)
  message(FATAL_ERROR "a missing device did not render on the CPU (${result}): ${out}${err}")
endif()
png_header("${WORK}/fallback.png" 80 60 8 2)
message(STATUS "${out}")
# A GPU type whose driver crashes or hangs while its devices are listed
# (mitcad#8167; the worker's switch stands in for the driver, also in a
# build without that type): it is skipped with its reason, no crash report
# is left, and the rest is listed and renders. A render on the CPU looks at
# no GPU type. Not on macOS, whose Metal is listed in the worker itself.
if(NOT CMAKE_HOST_APPLE)
  foreach(how crash hang)
    set(ENV{MITCAD_RENDER_TEST_GPU_LISTING} "ONEAPI:${how}")
    execute_process(COMMAND "${WORKER}" --list-devices RESULT_VARIABLE result OUTPUT_VARIABLE listed ERROR_VARIABLE err)
    set(skipped)
    if(result EQUAL 0)
      string(JSON first_type GET "${listed}" devices 0 type)
      string(JSON gpu_count LENGTH "${listed}" gpu_types)
      math(EXPR last "${gpu_count} - 1")
      foreach(i RANGE ${last})
        string(JSON type GET "${listed}" gpu_types ${i} type)
        if(type STREQUAL "ONEAPI")
          string(JSON skipped ERROR_VARIABLE no_reason GET "${listed}" gpu_types ${i} missing)
        endif()
      endforeach()
    endif()
    if(how STREQUAL "crash")
      set(expected "crashed")
    else()
      set(expected "timeout")
    endif()
    if(NOT result EQUAL 0 OR NOT first_type STREQUAL "CPU" OR NOT skipped STREQUAL expected OR err MATCHES "Crash report")
      message(FATAL_ERROR "a driver's ${how} was not told as '${expected}' (${result}): ${listed}${err}")
    endif()
  endforeach()
  set(ENV{MITCAD_RENDER_TEST_GPU_LISTING} "ONEAPI:crash")
  execute_process(COMMAND "${CLI}" render --list-devices --worker "${WORKER}" RESULT_VARIABLE result
                  OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT result EQUAL 0 OR NOT out MATCHES "^CPU\tCPU\t"
     OR NOT err MATCHES "Warning: Intel oneAPI GPUs were skipped: their driver stopped")
    message(FATAL_ERROR "--list-devices with a crashing driver (${result}): ${out}${err}")
  endif()
  run(${render} --size 80x60 --samples 2 --device auto -o "${WORK}/skipped.png")
  png_header("${WORK}/skipped.png" 80 60 8 2)
  execute_process(COMMAND "${WORKER}" --bench 64x48 --samples 2 --device cpu RESULT_VARIABLE result
                  OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT result EQUAL 0 OR NOT out MATCHES "render-device CPU" OR err MATCHES "render-gpu-skipped")
    message(FATAL_ERROR "a render on the CPU looked for GPUs (${result}): ${out}${err}")
  endif()
  unset(ENV{MITCAD_RENDER_TEST_GPU_LISTING})
endif()
message(STATUS "Render test passed")
