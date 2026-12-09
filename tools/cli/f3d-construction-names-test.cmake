# SPDX-License-Identifier: MIT
# Renamed construction planes, axes and points (mitcad#3976): reference models
# of MITCAD_F3D_MODELS (never committed), found by their content ids (the first
# 16 hex digits of the file's SHA-256). The `.f3d` file keeps such a name in
# the item's own plane, axis or point object, not in the timeline item's tail,
# which holds only the default name; before, every such item came in with its
# default name (an offset plane named Plane5 came in as Plane1). Imported with
# mitcad-cli import-f3d, each construction item's row carries the name the
# file gives it. Skipped without the design.
#
#   VARIANT=plane   a block, a plane 5 mm above XY named Plane5, a hole
#   VARIANT=axes    a block with a hole, four renamed axes, two renamed planes
#   VARIANT=points  a block, three renamed points and a plane through them
#
# cmake -DCLI=<mitcad-cli> -DVARIANT=<variant> -P f3d-construction-names-test.cmake

if(NOT DEFINED CLI OR NOT DEFINED VARIANT)
  message(FATAL_ERROR "f3d-construction-names-test.cmake needs -DCLI=... -DVARIANT=...")
endif()

# Rows as "<timeline index>|<name>|<object type>".
if(VARIANT STREQUAL "plane")
  set(content_id "aee8f1492e511eb5")
  set(bytes 52268)
  set(rows "2|Plane5|ConstructionPlane")
elseif(VARIANT STREQUAL "axes")
  set(content_id "d24b4087c8e47d51")
  set(bytes 68963)
  set(rows
    "4|Diagonal|ConstructionAxis"
    "5|Edge|ConstructionAxis"
    "6|X30|ConstructionPlane"
    "7|Y20|ConstructionPlane"
    "8|Planes|ConstructionAxis"
    "9|HoleAxis|ConstructionAxis")
elseif(VARIANT STREQUAL "points")
  set(content_id "a935abf9a93aacd8")
  set(bytes 47642)
  set(rows
    "2|PA|ConstructionPoint"
    "3|PB|ConstructionPoint"
    "4|PC|ConstructionPoint"
    "5|Plane1|ConstructionPlane")
else()
  message(FATAL_ERROR "f3d-construction-names-test.cmake: unknown VARIANT ${VARIANT}")
endif()
set(label "construction names ${VARIANT}")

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
foreach(expected IN LISTS rows)
  string(REPLACE "|" ";" parts "${expected}")
  list(GET parts 0 index)
  list(GET parts 1 name)
  list(GET parts 2 type)
  # The item's row: "<index> <name> <object type> <outcome>".
  string(REGEX MATCH "\n +${index} [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES "^${index} ${name} +${type} ")
    string(APPEND failed "\n  item ${index} is not ${name} (${type}): ${row}")
  endif()
endforeach()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
list(LENGTH rows n)
message("${label}: ok (${n} construction items named as in the file)")
