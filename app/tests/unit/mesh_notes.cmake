# SPDX-License-Identifier: MIT
# The mesh's and the refinement's notes in the Results panel
# (mitcad#sim-mend-mesh, simulate/MeshNotes.hpp): plain Qt Core.
target_sources(test_app PRIVATE tests/mesh_notes.cpp simulate/MeshNotes.cpp simulate/MeshNotes.hpp
               framework/ModelMessages.cpp framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)
