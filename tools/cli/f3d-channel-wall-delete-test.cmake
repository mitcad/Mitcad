# SPDX-License-Identifier: MIT
# Delete Face of a wall of a closed channel (mitcad#4226): designs of
# MITCAD_F3D_BACKUP and MITCAD_F3D_CORPUS (never committed; two versions of
# one design), found by their content ids (the first 8 hex digits of their
# SHA-256). Their DeleteFace1 and DeleteFace2 each delete a piece of a pipe
# cut's cylinder that is one wall of a thin channel inside the body, 44 mm
# long, its section a curvilinear triangle about 0.12 mm2 (the cylinder and
# two plane strips meeting each other at concave edges); the two are mirror
# images of each other. The other walls cannot close the gap the deleted
# one leaves, so the file's delete fills the channel (the body from 50 to
# 47 faces, 5.24 mm3 more; then 47 to 44 faces, 5.32 mm3). Before the fix
# the geometry kernel refused both ("the neighbouring faces do not close the
# gap") and the import fell back to the file's bodies.
#
# Imported with mitcad-cli import-f3d: DeleteFace1 and DeleteFace2 come in
# parametric and verified against the file's history. Each design found is
# checked; skipped when neither is there. With DESIGN only that one
# (mitcad#4897): each design is a test of its own,
# cli.f3d_channel_wall_delete.<id>, as the two imports one after the other
# took 150 to 270 s in one test, and over 300 s on a loaded check machine.
#
# cmake -DCLI=<mitcad-cli> [-DDESIGN=<content id>] -P f3d-channel-wall-delete-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-channel-wall-delete-test.cmake needs -DCLI=...")
endif()

# Content id and size of each version.
set(designs "ebd77010:553380" "a33cb893:471274")
set(label "f3d channel wall delete")
if(DEFINED DESIGN)
  set(chosen "")
  foreach(entry IN LISTS designs)
    if(entry MATCHES "^${DESIGN}:")
      list(APPEND chosen "${entry}")
    endif()
  endforeach()
  if(chosen STREQUAL "")
    message(FATAL_ERROR "${label}: no design ${DESIGN} in this test")
  endif()
  set(designs "${chosen}")
endif()

string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
set(found "")
foreach(folder IN LISTS folders)
  if(NOT IS_DIRECTORY "${folder}")
    continue()
  endif()
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    # (A name with ';' comes apart in the list, and a file may not be
    # readable: such paths are not the designs.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    file(SIZE "${f}" size)
    foreach(design IN LISTS designs)
      string(REPLACE ":" ";" parts "${design}")
      list(GET parts 0 design_id)
      list(GET parts 1 bytes)
      # (Only files of a design's size are hashed.)
      if(NOT size EQUAL bytes OR found MATCHES "${design_id}")
        continue()
      endif()
      file(SHA256 "${f}" sum)
      string(SUBSTRING "${sum}" 0 8 id)
      if(id STREQUAL design_id)
        list(APPEND found "${design_id}=${f}")
      endif()
    endforeach()
  endforeach()
endforeach()
if(found STREQUAL "")
  set(wanted "")
  foreach(entry IN LISTS designs)
    string(REGEX REPLACE ":.*" "" design_id "${entry}")
    list(APPEND wanted "${design_id}")
  endforeach()
  string(REPLACE ";" " or " wanted "${wanted}")
  message("${label}: skipped (no design ${wanted} in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

set(failed "")
set(seen "")
foreach(entry IN LISTS found)
  string(FIND "${entry}" "=" at)
  string(SUBSTRING "${entry}" 0 ${at} design_id)
  math(EXPR from "${at} + 1")
  string(SUBSTRING "${entry}" ${from} -1 design)
  execute_process(COMMAND "${CLI}" import-f3d "${design}"
    RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT code EQUAL 0)
    message(FATAL_ERROR "${label}: mitcad-cli import-f3d of ${design_id} exited with ${code}\n${out}")
  endif()
  foreach(item DeleteFace1 DeleteFace2)
    string(REGEX MATCH "\n +[0-9]+ ${item} [^\n]*" row "${out}")
    string(STRIP "${row}" row)
    if(NOT row MATCHES " parametric -> F[0-9]+ [^\n]*\\(verified\\)")
      string(APPEND failed "\n  ${design_id} ${item}: ${row}")
    endif()
  endforeach()
  list(APPEND seen "${design_id}")
endforeach()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
string(REPLACE ";" ", " seen "${seen}")
message("${label}: ok (${seen}: DeleteFace1 and DeleteFace2 parametric, verified)")
