# SPDX-License-Identifier: MIT
# Mount Component refuses a component that has only meshes (mitcad#4374):
# with the real kernel a block written to STL and read back is a mesh body
# (the mock kernel gives no body kinds), and its mount setup is refused in
# words with nothing changed. Writes its STL to its own working directory.
set(build_mount_mesh_refused "${CMAKE_CURRENT_BINARY_DIR}/build-mount-mesh-refused")
file(MAKE_DIRECTORY "${build_mount_mesh_refused}")
add_test(NAME cli.build_mount_mesh_refused
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_mount_mesh_refused.json")
set_tests_properties(cli.build_mount_mesh_refused PROPERTIES WORKING_DIRECTORY "${build_mount_mesh_refused}")
