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
# positions place differently, which stay copied. The bundle checks after
# it (bundle-dev-995 and -996) still showed 288 repeats, 155 of them kept by
# a rule of the copies above, so the caps are those: 288 repeats in all
# and 155 by those rules (exact since mitcad#5363, below). The trace now names which rule of the
# copies above keeps each one (the positions inside placing occurrences
# differently along a component's paths, occurrences hidden inside, a copy
# made for a reference's context, a body named without a context), and the
# test prints the repeats by that rule, the components each rule keeps and
# the copies made (by a second arrangement's fill, inside a copy, for a
# reference's context), so the bundle check's log says why they stay.
# The copies made for a reference's context share the components placed
# alike too (mitcad#5339): a repeat counted for a reference's context is one
# whose copy the reference itself needs (it is in an occurrence of the
# component, an earlier reference of the item in another), and the trace
# then names the reference and the occurrence; without such a line none is
# counted for a context. The kept log of bundle-dev-1000 shows that each of
# the five copies for a context copied only the referenced level (4 to 10
# features): the components placed alike that were counted for a context
# were not copied by them, the 25 repeats came from a second arrangement's
# fill and are now named with the rule that keeps that fill's copy.
# The caps are the breakdown itself (mitcad#5363): 288 repeats in all, 155
# of them kept by a rule of the copies above, none counted for a
# reference's context. A count above a cap fails as before; a count below
# it fails too, saying to lower the cap to the printed number, so that the
# caps keep equal to what the import does. (A copy for a context copies
# nothing more than before here: only the referenced level, so mitcad#5339
# moves the 25 repeats from "for a reference's context" to the rule of the
# components inside them and leaves both numbers as they were.)
# Dev's checks from bundle-dev-1028 on (dev after publish-dev-1027) print
# 286 repeats, 154 of them placed differently along a component's paths, so
# the caps are lowered to those (mitcad#5439).
# Skipped when the design is not there.
#
# With WORK (mitcad#5868), the import's report and trace are written there
# and its items of 1 s or more and the trace's steps of 5 s or more are
# printed, where its time goes. Since mitcad#5920 the fills evaluate the
# copies' components side by side on the recompute's workers: the test
# prints on how many threads, and each copy (and the placing of the
# occurrences inside) whose evaluations took 5 s or more with its longest
# features.
#
# cmake -DCLI=<mitcad-cli> [-DWORK=<folder>] -P f3d-relationship-slides-inside-copy-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-relationship-slides-inside-copy-test.cmake needs -DCLI=...")
endif()

set(design_id "65f86476")
set(bytes 577615)
set(label "f3d relationship slides inside copy")
# The breakdown the bundle checks print (mitcad#5363): the repeated
# evaluations in all and those a rule of the copies above keeps (lowered
# from 288 and 155 by mitcad#5439).
set(cap_again 286)
set(cap_by_rule 154)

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
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over, not sized; mitcad#5201.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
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
# With WORK (mitcad#5868: the import took 273-522 s in the bundle checks):
# the import's report there, its items of 1 s or more on the import's clock
# printed, and its trace kept in trace.log with the longest steps between
# its time-stamped lines printed, so that a check's log says where the
# import's time goes.
set(report_arguments "")
if(DEFINED WORK)
  file(MAKE_DIRECTORY "${WORK}")
  set(report_arguments --report "${WORK}/report.json")
endif()
string(TIMESTAMP began "%s" UTC)
execute_process(COMMAND "${CLI}" import-f3d "${design}" ${report_arguments}
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(TIMESTAMP ended "%s" UTC)
unset(ENV{MITCAD_IMPORT_TRACE})
if(DEFINED WORK)
  math(EXPR wall "${ended} - ${began}")
  message("${label}: imported in ${wall} s of the wall clock")
  file(WRITE "${WORK}/trace.log" "${err}")
  include("${CMAKE_CURRENT_LIST_DIR}/slow-steps.cmake")
  if(EXISTS "${WORK}/report.json")
    file(READ "${WORK}/report.json" report)
    mitcad_slow_items("${label}" "${report}")
  endif()
  # The trace's longest steps: the gaps of 5 s or more between two of its
  # time-stamped lines ("import: [<s>] ..."), the ten longest, each with the
  # line it starts at.
  # (One list item a line: CMake's list separator and brackets, which keep
  # a list item from being split, taken out first, as slow-steps.cmake
  # does.)
  string(REPLACE ";" "," plain "${err}")
  string(REPLACE "[" "(" plain "${plain}")
  string(REPLACE "]" ")" plain "${plain}")
  string(REPLACE "\\" "/" plain "${plain}")
  string(REGEX MATCHALL "import: \\([0-9]+\\.[0-9][0-9]\\) [^\n]*" stamped "${plain}")
  set(plain "")
  set(previous "")
  set(gaps "")
  foreach(line IN LISTS stamped)
    if(NOT line MATCHES "^import: \\(([0-9]+)\\.([0-9][0-9])\\) (.*)$")
      continue()
    endif()
    # (The matches kept before the next regular expression resets them.)
    set(seconds "${CMAKE_MATCH_1}")
    set(words "${CMAKE_MATCH_3}")
    string(REGEX REPLACE "^0+([0-9])" "\\1" hundredths "${CMAKE_MATCH_2}")
    math(EXPR at "${seconds} * 100 + ${hundredths}")
    if(NOT previous STREQUAL "")
      math(EXPR gap "${at} - ${previous}")
      if(gap GREATER_EQUAL 500)
        string(SUBSTRING "${previous_words}" 0 160 shown)
        string(REPLACE ";" "," shown "${shown}")
        math(EXPR whole "${gap} / 100")
        math(EXPR rest "${gap} % 100")
        if(rest LESS 10)
          set(rest "0${rest}")
        endif()
        # (Zero-padded first, so that the list sorts by the gap.)
        string(LENGTH "${gap}" digits)
        set(padded "${gap}")
        foreach(i RANGE ${digits} 9)
          string(PREPEND padded "0")
        endforeach()
        list(APPEND gaps "${padded}|${whole}.${rest} s after: ${shown}")
      endif()
    endif()
    set(previous "${at}")
    set(previous_words "${words}")
  endforeach()
  list(SORT gaps ORDER DESCENDING)
  list(LENGTH gaps count)
  if(count GREATER 10)
    list(SUBLIST gaps 0 10 gaps)
  endif()
  foreach(gap IN LISTS gaps)
    string(REGEX REPLACE "^[0-9]+\\|" "" gap "${gap}")
    message("${label}: slow step: ${gap}")
  endforeach()
  message("${label}: the import's trace in ${WORK}/trace.log, ${count} steps of 5 s or more")
  # The fills' threads, and what each copy's recompute and the placing of
  # the occurrences inside evaluated when it took 5 s or more, with its
  # longest features (mitcad#5920).
  # (Brackets and list separators taken out first, as above.)
  string(REPLACE ";" "," plain "${err}")
  string(REPLACE "[" "(" plain "${plain}")
  string(REPLACE "]" ")" plain "${plain}")
  string(REGEX MATCHALL "import: \\([0-9.]+\\) the copies' features evaluated on up to [0-9]+ threads"
         threads "${plain}")
  foreach(line IN LISTS threads)
    string(REGEX REPLACE "^import: \\([0-9.]+\\) " "" line "${line}")
    message("${label}: ${line}")
  endforeach()
  string(REGEX MATCHALL
         "import: \\([0-9.]+\\) (the copy in|the occurrences inside placed|the last component inside)[^\n]* s of evaluation[^\n]*"
         evaluations "${plain}")
  set(plain "")
  foreach(line IN LISTS evaluations)
    if(NOT line MATCHES ", ([0-9]+)\\.[0-9]+ s of evaluation")
      continue()
    endif()
    if(CMAKE_MATCH_1 GREATER_EQUAL 5)
      string(REGEX REPLACE "^import: \\([0-9.]+\\) " "" line "${line}")
      string(SUBSTRING "${line}" 0 400 line)
      message("${label}: slow fill: ${line}")
    endif()
  endforeach()
endif()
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
# As many repeats as the bundle checks print (mitcad#5053, mitcad#5174 and
# after mitcad#5339: 288; 286 since mitcad#5439); fewer fail too, to lower
# the cap.
set(again 0)
foreach(line IN LISTS documents)
  if(line MATCHES ", ([0-9]+) of them evaluated more than once$")
    math(EXPR again "${again} + ${CMAKE_MATCH_1}")
  endif()
endforeach()
if(again LESS cap_again)
  string(APPEND failed "\n  features evaluated more than once: ${again}, fewer than the cap of "
         "${cap_again}: lower cap_again in this test to ${again}")
endif()
if(again GREATER cap_again)
  string(APPEND failed "\n  features evaluated more than once: ${again}, more than ${cap_again}:")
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
# The repeats a rule of the copies above keeps (the positions inside, what is
# hidden inside and the bodies named without a context), by that rule
# (mitcad#5174), with the components each rule keeps.
set(by_rule 0)
set(apart 0)
set(hidden 0)
set(context 0)
set(body 0)
set(kept_by "")
foreach(line IN LISTS repeats)
  if(line MATCHES "because (.*) must differ \\(a rule of copy_also: ([^)]*)\\)$")
    math(EXPR by_rule "${by_rule} + 1")
    set(component "${CMAKE_MATCH_1}")
    set(rule "${CMAKE_MATCH_2}")
    list(APPEND kept_by "${component}: ${rule}")
    if(rule MATCHES "^the positions inside place")
      math(EXPR apart "${apart} + 1")
    elseif(rule MATCHES "^the design hides")
      math(EXPR hidden "${hidden} + 1")
    elseif(rule MATCHES "^a copy for a reference")
      math(EXPR context "${context} + 1")
    else()
      math(EXPR body "${body} + 1")
    endif()
  elseif(line MATCHES "must differ \\(a rule of copy_also")
    string(APPEND failed "\n  a repeat a rule of the copies above keeps without the rule's words: ${line}")
  endif()
endforeach()
list(REMOVE_DUPLICATES kept_by)
string(REGEX MATCHALL "import: copies keep a component of their own as [^\n]*" kept_rules "${trace}")
if(kept_rules STREQUAL "")
  string(APPEND failed "\n  the trace: no line of the components each rule of the positions inside keeps")
endif()
# As many repeats by those rules as the bundle checks print (155 since the
# first round of mitcad#5174, 154 since mitcad#5439); fewer fail too, to
# lower the cap.
if(by_rule LESS cap_by_rule)
  string(APPEND failed "\n  repeats a rule of the copies above keeps: ${by_rule}, fewer than the cap of "
         "${cap_by_rule}: lower cap_by_rule in this test to ${by_rule} "
         "(${apart} placed differently, ${hidden} hidden inside, ${context} for a reference's context, "
         "${body} a body named without a context)")
endif()
if(by_rule GREATER cap_by_rule)
  string(APPEND failed "\n  repeats a rule of the copies above keeps: ${by_rule}, more than ${cap_by_rule} "
         "(${apart} placed differently, ${hidden} hidden inside, ${context} for a reference's context, "
         "${body} a body named without a context):")
  foreach(line IN LISTS kept_rules kept_by)
    string(APPEND failed "\n    ${line}")
  endforeach()
endif()
# A repeat counted for a reference's context only where the trace names the
# reference that needs the copy (mitcad#5339; the trace says "of its own"
# there, mitcad#5363).
string(REGEX MATCHALL "import: [^\n]* keeps a component of (its|their) own for reference [^\n]*"
       needed "${trace}")
if(context GREATER 0 AND needed STREQUAL "")
  string(APPEND failed "\n  repeats counted for a reference's context: ${context}, "
         "with no reference named that needs the copy:")
  foreach(line IN LISTS kept_rules kept_by)
    string(APPEND failed "\n    ${line}")
  endforeach()
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: ${design_id}:${failed}")
endif()
# The copies made: a second arrangement's fill from the first one's copy,
# one inside a copy (`Linker::separate`), one for a reference's context.
string(REGEX MATCHALL "import: [^\n]* filled from the copy in [^\n]*" fills "${trace}")
string(REGEX MATCHALL "import: [^\n]* made unique inside a copy: [^\n]*" separated "${trace}")
string(REGEX MATCHALL "import: [^\n]* made unique for reference [^\n]*" for_contexts "${trace}")
list(LENGTH fills fill_count)
list(LENGTH separated separated_count)
list(LENGTH for_contexts context_count)
set(detail "")
foreach(line IN LISTS kept_rules)
  string(APPEND detail "\n  ${line}")
endforeach()
string(APPEND detail "\n  ${alike}")
string(APPEND detail "\n  the components the repeats are kept by, with the rule:")
foreach(line IN LISTS kept_by)
  string(APPEND detail "\n    ${line}")
endforeach()
string(APPEND detail "\n  copies made: ${fill_count} second arrangements filled from the first one's copy, "
       "${separated_count} inside a copy, ${context_count} for a reference's context:")
foreach(line IN LISTS fills separated for_contexts)
  string(APPEND detail "\n    ${line}")
endforeach()
# (The components a reference itself needs copied, mitcad#5339.)
foreach(line IN LISTS needed)
  string(APPEND detail "\n  ${line}")
endforeach()
message("${label}: ${design_id}: every relationship row in, no item partial, "
        "the named documents shared, ${again} repeated evaluations each with its rule "
        "(${by_rule} kept by a rule of the copies above: ${apart} placed differently, "
        "${hidden} hidden inside, ${context} for a reference's context, ${body} a body named "
        "without a context)${detail}")
