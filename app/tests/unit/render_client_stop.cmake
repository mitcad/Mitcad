# SPDX-License-Identifier: MIT
# The render worker's client after stop() (mitcad#7903): no signal comes of
# what a stopped worker still says, and the client starts another one. The
# worker is a stand-in that says "ready" once more after "stop"
# (tests/render_client_stub_worker.cpp, Qt Core only: app.unit's PATH has
# Qt's DLLs, which it inherits). Not on macOS, where RenderClient.cpp needs
# the embedded render service, whose stop drops the events by itself.
if(NOT APPLE)
  add_executable(test_render_client_stub tests/render_client_stub_worker.cpp)
  target_include_directories(test_render_client_stub PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
  target_link_libraries(test_render_client_stub PRIVATE Qt6::Core mitcad_warnings)
  target_sources(test_app PRIVATE tests/render_client_stop.cpp
    render/FrameMemory.cpp render/FrameMemory.hpp
    render/RenderClient.cpp render/RenderClient.hpp)
  add_dependencies(test_app test_render_client_stub)
  target_compile_definitions(test_app PRIVATE
    "MITCAD_TEST_RENDER_CLIENT_STUB=\"$<TARGET_FILE:test_render_client_stub>\"")
endif()
