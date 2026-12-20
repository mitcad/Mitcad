# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# 2D drafting through MCP (mitcad#4751), over mitcad-cli's stdio transport:
# a drawing made, a line typed on its command line entry by entry (the
# command, its two points, Enter) and read back by model_query's
# drafting_query, which gives an agent a page (the window's lines with the
# total) and drafting_pick; a page asked of one entity.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<test folder> -P mcp-drafting-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "mcp-drafting-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(MAKE_DIRECTORY "${WORK}")

set(input "")
# request(<id> <tool> <arguments>): one tools/call line.
function(request id tool arguments)
  string(APPEND input "{\"jsonrpc\": \"2.0\", \"id\": ${id}, \"method\": \"tools/call\", "
                      "\"params\": {\"name\": \"${tool}\", \"arguments\": ${arguments}}}\n")
  set(input "${input}" PARENT_SCOPE)
endfunction()
# line(<id> <input>): one entry of the drawing D1's command line.
function(line id entry)
  request(${id} model_command
    "{\"document\": \"D1\", \"command\": {\"cmd\": \"drafting_command_line\", \"drawing\": \"D1\", \"input\": ${entry}}}")
  set(input "${input}" PARENT_SCOPE)
endfunction()

string(APPEND input
  [=[{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "mcp-drafting-test", "version": "1"}}}]=] "\n"
  [=[{"jsonrpc": "2.0", "method": "notifications/initialized"}]=] "\n")
request(2 document_create "{}")
request(3 model_command [=[{"document": "D1", "command": {"cmd": "add_drawing", "size": "A3"}}]=])
line(4 [=[{"input": "text", "text": "line"}]=])
line(5 [=[{"input": "point", "at": [10, 20]}]=])
line(6 [=[{"input": "text", "text": "@40,0"}]=])
line(7 [=[{"input": "enter"}]=])
request(8 model_query [=[{"document": "D1", "query": {"query": "drafting_query", "drawing": "D1", "window": [[0, 0], [100, 100]]}}]=])
request(9 model_query [=[{"document": "D1", "query": {"query": "drafting_pick", "drawing": "D1", "at": [30, 20.2], "tolerance": 0.5}}]=])
request(10 model_query [=[{"document": "D1", "query": {"query": "drafting_query", "drawing": "D1", "window": [[0, 0], [100, 100]], "offset": 1, "limit": 1}}]=])
file(WRITE "${WORK}/requests.jsonl" "${input}")

execute_process(COMMAND "${CLI}" mcp --workspace "${WORK}"
                INPUT_FILE "${WORK}/requests.jsonl"
                RESULT_VARIABLE status OUTPUT_VARIABLE output ERROR_VARIABLE errors)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "mitcad-cli mcp: exit status '${status}':\n${errors}")
endif()

# check(<response> <what> <expected> <json path>...): the value at the path.
function(check response what expected)
  string(JSON value ERROR_VARIABLE failure GET "${response}" ${ARGN})
  if(failure OR NOT "${value}" STREQUAL "${expected}")
    message(FATAL_ERROR "${what}: '${ARGN}' is '${value}', '${expected}' expected ${failure}:\n${response}")
  endif()
endfunction()
# number(<response> <what> <expected> <json path>...): a whole number, as
# written with or without a fraction of zeros.
function(number response what expected)
  string(JSON value ERROR_VARIABLE failure GET "${response}" ${ARGN})
  string(REGEX REPLACE "\\.0+$" "" value "${value}")
  if(failure OR NOT value STREQUAL "${expected}")
    message(FATAL_ERROR "${what}: '${ARGN}' is '${value}', '${expected}' expected ${failure}:\n${response}")
  endif()
endfunction()

set(checked 0)
set(handle "")
while(NOT output STREQUAL "")
  string(FIND "${output}" "\n" end)
  if(end EQUAL -1)
    message(FATAL_ERROR "an MCP response without its newline: ${output}")
  endif()
  string(SUBSTRING "${output}" 0 ${end} response)
  math(EXPR next "${end} + 1")
  string(SUBSTRING "${output}" ${next} -1 output)
  # Notifications (no id) are not answers.
  string(JSON id ERROR_VARIABLE notification GET "${response}" id)
  if(notification)
    continue()
  endif()
  string(JSON result ERROR_VARIABLE missing GET "${response}" result)
  if(missing)
    message(FATAL_ERROR "request ${id}: no result:\n${response}")
  endif()
  if(id GREATER_EQUAL 2)
    check("${response}" "request ${id}" OFF result isError)
  endif()
  if(id EQUAL 4)
    # The command asks for its first point.
    check("${response}" "the line started" "point" result structuredContent result prompt ask)
  elseif(id EQUAL 7)
    check("${response}" "Enter" "finished" result structuredContent result ended)
  elseif(id EQUAL 8)
    set(what "the window read back")
    # MCP gives a page of at most 500 entities, with the count.
    check("${response}" "${what}" 1 result structuredContent result total)
    check("${response}" "${what}" 0 result structuredContent result offset)
    check("${response}" "${what}" "LINE" result structuredContent result entities 0 type)
    number("${response}" "${what}" 10 result structuredContent result entities 0 start 0)
    number("${response}" "${what}" 20 result structuredContent result entities 0 start 1)
    number("${response}" "${what}" 50 result structuredContent result entities 0 end 0)
    number("${response}" "${what}" 20 result structuredContent result entities 0 end 1)
    string(JSON handle GET "${response}" result structuredContent result entities 0 handle)
  elseif(id EQUAL 9)
    check("${response}" "the line picked" "${handle}" result structuredContent result entity handle)
  elseif(id EQUAL 10)
    set(what "a page past the line")
    check("${response}" "${what}" 1 result structuredContent result total)
    check("${response}" "${what}" 1 result structuredContent result offset)
    string(JSON count LENGTH "${response}" result structuredContent result entities)
    if(NOT count EQUAL 0)
      message(FATAL_ERROR "${what}: ${count} entities, none expected:\n${response}")
    endif()
  endif()
  math(EXPR checked "${checked} + 1")
endwhile()
# initialize and the nine tool calls answer.
if(NOT checked EQUAL 10)
  message(FATAL_ERROR "${checked} MCP responses, 10 expected:\n${errors}")
endif()
