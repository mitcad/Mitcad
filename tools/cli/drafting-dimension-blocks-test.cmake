# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A mitcad-cli run script's DXF export writes its dimensions' blocks
# (mitcad#5086, mitcad#5033): run_script_steps installs the drafting
# dimension layout as DocumentApi::command does, once per process, so only
# a script run in a process of its own tests it. The script
# (tests/drafting_dimension_blocks.json) makes a linear and a radius
# dimension and writes the drawing as dimension-blocks.dxf in the working
# folder; the file's model space has the two DIMENSIONs (DXF 70: 0 and 4),
# each naming (DXF 2) a *D block of its own that the BLOCKS section
# defines with something drawn in it. Without the layout the writer makes
# no block and a dimension is written without one.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPT=<script.json> -DWORK=<folder> -P drafting-dimension-blocks-test.cmake

foreach(var CLI SCRIPT WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "drafting-dimension-blocks-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

# The script's relative path is the working folder's.
execute_process(COMMAND "${CLI}" run "${SCRIPT}" WORKING_DIRECTORY "${WORK}"
                RESULT_VARIABLE status OUTPUT_VARIABLE text ERROR_VARIABLE errors)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "mitcad-cli run ${SCRIPT}: exit status '${status}':\n${text}\n${errors}")
endif()
set(dxf "${WORK}/dimension-blocks.dxf")
if(NOT EXISTS "${dxf}")
  message(FATAL_ERROR "the script wrote no ${dxf}:\n${text}\n${errors}")
endif()

# The file's lines as a list: the characters a list takes apart (';', the
# brackets, a backslash before the separator) changed first; the names and
# numbers read here have none. Each line starts with '|' in the list, so
# that an empty value is an element too.
file(READ "${dxf}" content)
string(REPLACE "\r" "" content "${content}")
string(REPLACE "\\" "/" content "${content}")
string(REPLACE ";" "," content "${content}")
string(REPLACE "[" "(" content "${content}")
string(REPLACE "]" ")" content "${content}")
string(REPLACE "\n" ";|" lines "|${content}")

# Read as group code and value pairs:
# - section: the SECTION being read (its DXF 2);
# - entity: the type (DXF 0) of the entity or object being read;
# - block, block_size: the BLOCK being read in BLOCKS and how many
#   entities it holds so far; block_names, block_sizes: the *D blocks;
# - dim_block, dim_kind: the model space's DIMENSION being read, its
#   block and its kind (DXF 70's lowest three bits); dim_blocks,
#   dim_kinds: those read ("none" for no block).
set(code_next TRUE)
set(code "")
set(section "")
set(entity "")
set(block "")
set(block_size 0)
set(block_names "")
set(block_sizes "")
set(dim_block "")
set(dim_kind "")
set(dim_blocks "")
set(dim_kinds "")
foreach(line IN LISTS lines)
  string(SUBSTRING "${line}" 1 -1 line)
  if(code_next)
    string(STRIP "${line}" code)
    set(code_next FALSE)
    continue()
  endif()
  set(code_next TRUE)
  string(STRIP "${line}" value)
  if(code STREQUAL "0")
    # The DIMENSION before this group ends here.
    if(entity STREQUAL "DIMENSION" AND section STREQUAL "ENTITIES")
      if(dim_block STREQUAL "")
        set(dim_block "none")
      endif()
      list(APPEND dim_blocks "${dim_block}")
      list(APPEND dim_kinds "${dim_kind}")
    endif()
    set(entity "${value}")
    set(dim_block "")
    set(dim_kind "")
    if(section STREQUAL "BLOCKS")
      if(value STREQUAL "ENDBLK")
        if(block MATCHES "^\\*D")
          list(APPEND block_names "${block}")
          list(APPEND block_sizes "${block_size}")
        endif()
        set(block "")
      elseif(NOT value STREQUAL "BLOCK" AND NOT block STREQUAL "")
        math(EXPR block_size "${block_size} + 1")
      endif()
    endif()
    if(value STREQUAL "ENDSEC")
      set(section "")
    endif()
  elseif(code STREQUAL "2")
    if(entity STREQUAL "SECTION")
      set(section "${value}")
    elseif(entity STREQUAL "BLOCK" AND section STREQUAL "BLOCKS")
      set(block "${value}")
      set(block_size 0)
    elseif(entity STREQUAL "DIMENSION")
      set(dim_block "${value}")
    endif()
  elseif(code STREQUAL "70" AND entity STREQUAL "DIMENSION" AND dim_kind STREQUAL "")
    math(EXPR dim_kind "${value} & 7")
  endif()
endforeach()

set(read "the model space's dimensions' blocks: '${dim_blocks}', their kinds: '${dim_kinds}'; \
the *D blocks: '${block_names}', their entities: '${block_sizes}'")
list(LENGTH dim_blocks dimensions)
if(NOT dimensions EQUAL 2)
  message(FATAL_ERROR "${dxf}: ${dimensions} dimensions in the model space, 2 expected; ${read}")
endif()
set(kinds ${dim_kinds})
list(SORT kinds)
if(NOT "${kinds}" STREQUAL "0;4")
  message(FATAL_ERROR "${dxf}: a linear (0) and a radius (4) dimension expected; ${read}")
endif()
set(named "")
foreach(name IN LISTS dim_blocks)
  if(name STREQUAL "none")
    message(FATAL_ERROR "${dxf}: a dimension names no block (DXF 2); ${read}")
  endif()
  list(FIND block_names "${name}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "${dxf}: a dimension names ${name}, which the BLOCKS section does not define; ${read}")
  endif()
  list(GET block_sizes ${at} size)
  if(size EQUAL 0)
    message(FATAL_ERROR "${dxf}: the block ${name} of a dimension is empty; ${read}")
  endif()
  list(FIND named "${name}" twice)
  if(NOT twice EQUAL -1)
    message(FATAL_ERROR "${dxf}: two dimensions name ${name}; ${read}")
  endif()
  list(APPEND named "${name}")
endforeach()
