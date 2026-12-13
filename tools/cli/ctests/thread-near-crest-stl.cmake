# SPDX-License-Identifier: MIT
# A modelled M68x1.5 thread in a blind bore a tenth of a micrometre inside
# its minor diameter (mitcad#4529, GitHub #1582), with the real kernel: the
# bore entered as 66.376 mm and one fitted to the thread with fit_faces
# are the thread's crest, and both bodies are written to STL and read back
# as closed meshes (and the first to STEP). Writes its files to its own
# working directory.
set(thread_near_crest_stl "${CMAKE_CURRENT_BINARY_DIR}/thread-near-crest-stl")
file(MAKE_DIRECTORY "${thread_near_crest_stl}")
add_test(NAME cli.thread_near_crest_stl
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/thread_near_crest_stl.json")
set_tests_properties(cli.thread_near_crest_stl PROPERTIES WORKING_DIRECTORY "${thread_near_crest_stl}" TIMEOUT 600)
