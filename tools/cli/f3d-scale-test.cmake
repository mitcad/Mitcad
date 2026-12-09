# SPDX-License-Identifier: MIT
# The reference scales of bodies (mitcad#3935): three designs of
# MITCAD_F3D_MODELS (never committed), found by their content ids (the first
# 16 hex digits of the file's SHA-256), each a 10 mm cube at the origin
# scaled by a Scale item: VARIANT=uniform by 2 about the origin (a 20 mm
# cube), VARIANT=axes by 2, 1 and 0.5 along the axes about the origin
# (20 x 10 x 5 mm), VARIANT=point by 2 about a construction point at the
# cube's far corner, beside a peg and two more construction points (the
# cube spans -10..10 mm). Imported with mitcad-cli import-f3d, every item
# comes in parametric with its inputs read, the replay matches the file's
# bodies and the cube has the scaled volume. Before, the scale fell back to
# the stored bodies. Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -DVARIANT=uniform|axes|point -P f3d-scale-test.cmake

if(NOT DEFINED CLI OR NOT DEFINED VARIANT)
  message(FATAL_ERROR "f3d-scale-test.cmake needs -DCLI=... -DVARIANT=...")
endif()

if(VARIANT STREQUAL "uniform")
  set(content_id "9acd241f481c9fac")
  set(bytes 48205)
  set(items 3)
  set(inputs 2)
  set(volume "8000\\.0")
elseif(VARIANT STREQUAL "axes")
  set(content_id "fc7b8f26fd647b91")
  set(bytes 47490)
  set(items 3)
  set(inputs 2)
  set(volume "1000\\.0")
elseif(VARIANT STREQUAL "point")
  set(content_id "b6c94a1fa0e921d0")
  set(bytes 53588)
  set(items 8)
  set(inputs 6)
  set(volume "8000\\.0")
else()
  message(FATAL_ERROR "f3d-scale-test.cmake: VARIANT is uniform, axes or point")
endif()
set(label "scale ${VARIANT}")

set(models "$ENV{MITCAD_F3D_MODELS}")
set(files "")
if(NOT models STREQUAL "" AND IS_DIRECTORY "${models}")
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${models}/*.f3d")
endif()
set(design "")
foreach(file IN LISTS files)
  file(SIZE "${file}" size)
  # (Only files of the design's size are hashed.)
  if(NOT size EQUAL bytes)
    continue()
  endif()
  file(SHA256 "${file}" sha)
  string(SUBSTRING "${sha}" 0 16 id)
  if(id STREQUAL content_id)
    set(design "${file}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (MITCAD_F3D_MODELS has not the design)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "${items} timeline items: ${items} parametric, 0 partial, 0 fallback, 0 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(NOT out MATCHES "modeling inputs: ${inputs} read, 0 inferred, 0 unknown")
  string(REGEX MATCH "modeling inputs:[^\n]*" found "${out}")
  string(APPEND failed "\n  the inputs: ${found}")
endif()
# The scale's row: the last item, parametric and verified.
math(EXPR last "${items} - 1")
string(REGEX MATCH "\n +${last} [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F[0-9]+ \\(verified\\)")
  string(APPEND failed "\n  the scale: ${row}")
endif()
if(NOT out MATCHES "\\(F[0-9]+\\.b0\\): volume ${volume}[0-9]* mm3")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume[^\n]*" body "${out}")
  string(APPEND failed "\n  the cube: ${body}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${row})")
