# SPDX-License-Identifier: MIT
# A live MCP client's socket that closes while a call runs inside its
# readyRead is deleted only after that emission (mitcad#5466): a loopback
# connection and a nested event loop, plain Qt Network.
target_sources(test_app PRIVATE tests/mcp_socket_lifetime.cpp mcp/SocketLifetime.cpp mcp/SocketLifetime.hpp)
target_link_libraries(test_app PRIVATE Qt6::Network)
