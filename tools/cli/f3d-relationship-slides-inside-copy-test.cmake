# SPDX-License-Identifier: MIT
# A relationship that slides a part inside a copy through an earlier
# relationship (mitcad#4511): a design of MITCAD_F3D_BACKUP (never
# committed), found by its content id (the first 8 hex digits of its
# SHA-256), with the documents it inserts in the reference folder beside it
# (`<design> vN.refs/`). One of its relationships puts a nut block flush
# with a second one, whose axis an earlier relationship holds on a threaded
# rod inside an inserted frame; the file slides the rod 15.28 mm inside the
# frame, which stays. Before, the set's solve moved the whole frame
# (1.684 mm, the rest of it far off) and the row was left out, the item
# partial.
#
# The design is imported with mitcad-cli import-f3d: its documents are
# linked from the reference folder, every relationship row comes in, no
# item is partial or falls back, the replay's bodies are the file's. With the
# import's trace on, the filling phase shares the copies of the documents
# whose faces and edges the design names without a context (mitcad#5053):
# nine traced as shared, no copy a whole one, no body named without a context
# keeping a component. Every feature still evaluated more than once is named
# with the rule that keeps its component copied (positions inside, the level
# a copy makes, a component made or given bodies by a feature, a feature that
# reads the assembly around it or another component), and there are at most
# 288 such repeats, as measured in the bundle check of mitcad#5053. The
# copies share the components the captured positions place occurrences in
# alike on every path (mitcad#5174): the trace lists them, and those the
# positions place differently, which stay copied; the count of repeats it
# then shows is printed (the cap to be lowered to it).
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-relationship-slides-inside-copy-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-relationship-slides-inside-copy-test.cmake needs -DCLI=...")
endif()

set(design_id "65f86476")
set(bytes 577615)
set(label "f3d relationship slides inside copy")

# The design under the folders of MITCAD_F3D_BACKUP (one folder or several
# separated by ':' or ';').
set(design "")
string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}")
string(REPLACE ":" ";" folders "${folders}")
foreach(folder IN LISTS folders)
  if(NOT IS_DIRECTORY "${folder}" OR NOT design STREQUAL "")
    continue()
  endif()
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    # (Only files of the design's size are hashed.)
    file(SIZE "${f}" size)
    if(NOT size EQUAL bytes)
      continue()
    endif()
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(design "${f}")
      break()
    endif()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (no design ${design_id} in MITCAD_F3D_BACKUP)")
  return()
endif()

# With the import's trace (MITCAD_IMPORT_TRACE): its filling phase says how
# often each linked document's features are evaluated (mitcad#4979).
set(ENV{MITCAD_IMPORT_TRACE} 1)
execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
unset(ENV{MITCAD_IMPORT_TRACE})
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: the import of ${design_id} failed (${code}):\n${out}\n${err}")
endif()

set(failed "")
if(NOT out MATCHES "documents referred to: 10 linked from their files, 0 not")
  string(REGEX MATCH "documents referred to:[^\n]*" found "${out}")
  string(APPEND failed "\n  the documents: ${found}")
endif()
if(NOT out MATCHES "62 timeline items: 32 parametric, 0 partial, 0 fallback, 30 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" found "${out}")
  string(APPEND failed "\n  the summary: ${found}")
endif()
if(NOT out MATCHES "relationships: 19 constraint sets, 44 of 44 constraints as rows")
  string(REGEX MATCH "relationships:[^\n]*" found "${out}")
  string(APPEND failed "\n  the relationships: ${found}")
endif()
if(NOT out MATCHES "GeometricRelationship10 +GeometricRelationship +parametric")
  string(REGEX MATCH "[^\n]*GeometricRelationship10 [^\n]*" found "${out}")
  string(APPEND failed "\n  GeometricRelationship10: ${found}")
endif()
# The filling phase's trace (mitcad#5053; ';' read as ',', so that a line
# stays one list element).
string(REPLACE ";" "," trace "${err}")
string(REGEX MATCHALL "import: document [^\n]*evaluated more than once" documents "${trace}")
string(REGEX MATCHALL "import: copies keep no component of their own for document [^\n]*"
       shared "${trace}")
string(REGEX MATCHALL "import: every copy is a whole one[^\n]*" whole "${trace}")
string(REGEX MATCHALL "import: copies keep a component of their own for the bodies named without a context: [^\n]*"
       named_bodies "${trace}")
string(REGEX MATCHALL "import:   [^\n]* evaluated [0-9]+ times[^\n]*" repeats "${trace}")
# The components the positions place alike in every copy (mitcad#5174) and
# those they keep copied.
string(REGEX MATCH "import: copies share the components every copy places the occurrences in alike[^\n]*"
       alike "${trace}")
string(REGEX MATCH "import: copies keep a component of their own for the positions inside: [^\n]*"
       kept "${trace}")
if(documents STREQUAL "")
  string(APPEND failed "\n  the trace: no line of the documents' evaluated features")
endif()
if(alike STREQUAL "" OR kept STREQUAL "")
  string(APPEND failed "\n  the trace: no line of the components the positions inside place alike or keep copied")
endif()
# The documents whose faces and edges the design names without a context
# share their copies' components, seen through the original's path.
list(LENGTH shared count)
if(NOT count EQUAL 9)
  string(APPEND failed "\n  documents named without a context traced as shared: ${count}, not 9")
endif()
foreach(line IN LISTS whole)
  string(APPEND failed "\n  ${line}")
endforeach()
# No body named without a context keeps a component of its own.
foreach(line IN LISTS named_bodies)
  if(NOT line MATCHES ": \\[\\]$")
    string(APPEND failed "\n  ${line}")
  endif()
endforeach()
# Every feature still evaluated more than once is named with its rule.
foreach(line IN LISTS repeats)
  if(NOT line MATCHES "times, its component is copied because .")
    string(APPEND failed "\n  a repeat without its rule: ${line}")
  endif()
endforeach()
# At most as many repeats as measured with the sharing of mitcad#5053.
set(again 0)
foreach(line IN LISTS documents)
  if(line MATCHES ", ([0-9]+) of them evaluated more than once$")
    math(EXPR again "${again} + ${CMAKE_MATCH_1}")
  endif()
endforeach()
if(again GREATER 288)
  string(APPEND failed "\n  features evaluated more than once: ${again}, more than 288:")
  foreach(line IN LISTS documents)
    if(NOT line MATCHES ", 0 of them evaluated more than once$")
      string(APPEND failed "\n    ${line}")
    endif()
  endforeach()
  string(REGEX MATCHALL "import: (copies keep|every copy)[^\n]*" rules "${trace}")
  foreach(line IN LISTS rules repeats)
    string(APPEND failed "\n    ${line}")
  endforeach()
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: ${design_id}:${failed}")
endif()
# The repeats a rule of the copies above keeps (the positions inside and the
# bodies named without a context), for the cap of mitcad#5174.
set(by_rule 0)
foreach(line IN LISTS repeats)
  if(line MATCHES "must differ \\(a rule of copy_also\\)")
    math(EXPR by_rule "${by_rule} + 1")
  endif()
endforeach()
message("${label}: ${design_id}: every relationship row in, no item partial, "
        "the named documents shared, ${again} repeated evaluations each with its rule "
        "(${by_rule} kept by a rule of the copies above)")
