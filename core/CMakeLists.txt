# SPDX-License-Identifier: MIT
# The bridge, the release tool mitcad-release of the automatic updates
# (mitcad#9, docs/updates.md) and the test runner mitcad-testrun
# (tools/testrun, mitcad#790; with the build's programs: build\dev\ on
# Windows, build/dev/core/ on Linux and macOS) and the file managers'
# thumbnailer mitcad-thumbnailer (thumbnailer/, mitcad#1539; the Linux
# AppImage carries it, cmake/AppImage.cmake). On Windows and macOS also the
# static library mitcad_thumbnailer_capi (thumbnailer-capi/, mitcad#1695):
# the thumbnailer's C ABI, which Explorer's thumbnail handler
# (app/thumbnails) and the Finder's Quick Look extension (mitcad#1696,
# cmake/MacQuickLook.cmake) link.
set(mitcad_rust_crates mitcad-ffi mitcad-update mitcad-testrun mitcad-thumbnailer)
if(WIN32 OR APPLE)
  list(APPEND mitcad_rust_crates mitcad-thumbnailer-capi)
endif()
corrosion_import_crate(MANIFEST_PATH Cargo.toml CRATES ${mitcad_rust_crates})
if(MITCAD_RUST_CACHE_ENVIRONMENT)
  corrosion_set_env_vars(mitcad_ffi ${MITCAD_RUST_CACHE_ENVIRONMENT})
  corrosion_set_env_vars(mitcad-release ${MITCAD_RUST_CACHE_ENVIRONMENT})
  corrosion_set_env_vars(mitcad-testrun ${MITCAD_RUST_CACHE_ENVIRONMENT})
  corrosion_set_env_vars(mitcad-thumbnailer ${MITCAD_RUST_CACHE_ENVIRONMENT})
  if(WIN32 OR APPLE)
    corrosion_set_env_vars(mitcad_thumbnailer_capi ${MITCAD_RUST_CACHE_ENVIRONMENT})
  endif()
endif()
if(WIN32 OR APPLE)
  target_include_directories(mitcad_thumbnailer_capi INTERFACE
    "${CMAKE_CURRENT_SOURCE_DIR}/thumbnailer-capi/include")
endif()
# Live updates (mitcad#89): TLS in the bridge (rustls with ring) takes
# random numbers from the system (bcrypt on Windows) and reads the system's
# root certificates (the Security framework on macOS). Corrosion links what
# Rust's standard library needs, not what crates add.
if(WIN32)
  target_link_libraries(mitcad_ffi INTERFACE bcrypt)
elseif(APPLE)
  # The simulation GPU backend adds wgpu's Metal and display dependencies
  # to the Rust archive. Every C++ consumer needs these, including tests.
  target_link_libraries(mitcad_ffi INTERFACE
    "-framework Security" "-framework CoreFoundation" "-framework Foundation"
    "-framework CoreGraphics" "-framework Metal")
  # The large Rust archive can put DWARF entries beyond the compact unwind
  # table's 16 MiB offset limit. The linker retains DWARF unwind information.
  include(CheckLinkerFlag)
  check_linker_flag(CXX "LINKER:-no_warn_eh_frame_too_large" MITCAD_LINKER_HAS_NO_WARN_EH_FRAME_TOO_LARGE)
  if(MITCAD_LINKER_HAS_NO_WARN_EH_FRAME_TOO_LARGE)
    target_link_options(mitcad_ffi INTERFACE "LINKER:-no_warn_eh_frame_too_large")
  endif()
endif()

# C++ side of the bridges: the generated mitcad_bridge/*.h and the adapters
# in cpp/bridge/, one per kernel family. Rust calls the geometry library
# through them, so the target links mitcad_geometry.
# The bridges are in two rlibs, linked into the static library mitcad_ffi
# (ffi-staticlib/, mitcad#792): the document's in mitcad-ffi-bridges (ffi/),
# the kernel's in mitcad-ffi-kernel (ffi-kernel/, mitcad#6633), whose list
# is the second one below. Corrosion reads the FILES from the src/ folder of
# the manifest that the CRATE target names, and imports only the static
# library, so these targets name the rlibs' manifests; the links below are
# the ones Corrosion makes for an imported CRATE.
add_library(mitcad_ffi_bridges_sources INTERFACE)
set_target_properties(mitcad_ffi_bridges_sources PROPERTIES
  INTERFACE_COR_PACKAGE_MANIFEST_PATH "${CMAKE_CURRENT_SOURCE_DIR}/ffi/Cargo.toml")
corrosion_add_cxxbridge(mitcad_bridge CRATE mitcad_ffi_bridges_sources FILES
  lib.rs
  # Automatic updates (mitcad#9).
  update.rs
  # A trial package's identity (mitcad#5973).
  appinfo.rs
  # The view's display normals of mesh bodies (mitcad#2795; Rust only).
  mesh_shading.rs
  # What the view shows, in groups (mitcad#7093; Rust only).
  view_groups.rs)

# The kernel's bridges. The target only generates them (nothing builds it);
# mitcad_bridge compiles them, after the list.
add_library(mitcad_ffi_kernel_sources INTERFACE)
set_target_properties(mitcad_ffi_kernel_sources PROPERTIES
  INTERFACE_COR_PACKAGE_MANIFEST_PATH "${CMAKE_CURRENT_SOURCE_DIR}/ffi-kernel/Cargo.toml")
corrosion_add_cxxbridge(mitcad_kernel_bridge CRATE mitcad_ffi_kernel_sources FILES
  kernel/boolean.rs
  kernel/dressup.rs
  kernel/exchange.rs
  kernel/extrude.rs
  kernel/profile.rs
  kernel/query.rs
  kernel/shape.rs
  kernel/transform.rs
  brep_import.rs
  kernel/analysis.rs
  kernel/datum.rs
  # Face operations (F2).
  kernel/faceops.rs
  # Profile features (F1).
  kernel/profile_feature.rs
  # Sketch references: face planes and projected curves (S1).
  kernel/sketch_ref.rs
  # Sweeps, lofts, pipes, coils, ribs and webs (F3).
  kernel/sweeps.rs
  # Sketch text (P3).
  kernel/text.rs
  # The result store (P7d).
  kernel/persist.rs
  # Cancellation inside an operation (P7e).
  kernel/cancel.rs
  # Triangle meshes for 3D printing (3MF export, mitcad#13).
  kernel/mesh.rs
  # The process's memory against its limits (mitcad#80).
  memory.rs
  # Shaded meshes of faces (USDZ export, mitcad#123).
  kernel/face_mesh.rs
  # Sheet material construction (mitcad#206).
  kernel/sheet.rs
  # The faces a run of features made, copied by a pattern.
  kernel/face_copy.rs
  # The tangent chains of a body's edges and faces, for the hover (mitcad#290).
  kernel/tangent_chain.rs
  # Contacts of a new Extrude's tool (mitcad#289).
  kernel/contact.rs
  # BUILD: the face names of derived parts (mitcad#375).
  kernel/build.rs
  # Contact sets: bodies that stop each other while joints move (mitcad#454).
  kernel/motion_contact.rs
  # Emboss: profiles wrapped onto cylinders (mitcad#458).
  kernel/emboss.rs
  # Thin extrusions along chains of sketch curves (mitcad#463).
  kernel/extrude_curves.rs
  # Boundary Fill: the cells tool bodies enclose (mitcad#457).
  kernel/boundary_fill.rs
  # Patch, Stitch and Thicken: surface bodies filled, sewn and made solid (mitcad#456).
  kernel/surfaces.rs
  # Surface modelling: surface bodies and their features (mitcad#455).
  kernel/surface_sweeps.rs
  # Surface modelling: Offset Surface, Ruled Surface and Extend (mitcad#455).
  kernel/surface_offsets.rs
  # Surface modelling: Trim, Untrim, Unstitch and Reverse Normal (mitcad#455).
  kernel/surface_edits.rs
  # Plastic part features: the bands of lips and grooves (mitcad#459).
  kernel/plastic.rs
  # Drawings: views with hidden lines removed and round holes (mitcad#471).
  kernel/drawing.rs
  # Gears: toothed profiles swept along their axis or ruled to an apex (mitcad#472).
  kernel/gear.rs
  # Surface modelling: Blend, Boundary, Match and Fair Surface (mitcad#455).
  kernel/surface_fills.rs
  # Faces moved by a rigid motion (mitcad#343).
  kernel/move_faces.rs
  # A planar face of a body extruded as a profile (mitcad#535).
  kernel/face_extrude.rs
  # A planar face of a body revolved as a profile (mitcad#539).
  kernel/face_revolve.rs
  # Display meshes kept in the result store (mitcad#858).
  kernel/display_mesh.rs
  # C++ exceptions under bridge calls as errors, tested (mitcad#937).
  kernel/exception_probe.rs
  # A Fillet's or Chamfer's picked edges as polylines (mitcad#957).
  kernel/input_edges.rs
  # Dogbones: the relief cylinders at a body's inside corners (mitcad#1011).
  kernel/dogbone.rs
  # Topology counts for Physical Properties (mitcad#1095).
  kernel/topology.rs
  # Outlines of faces seen along a direction: Project of a curved face (mitcad#1265).
  kernel/face_outline.rs
  # The assembly structure of STEP files (mitcad#1274).
  kernel/file_structure.rs
  # Repeated parts: bodies equal up to a rigid motion (mitcad#1277).
  kernel/repeated_parts.rs
  # Intersection curves: two sketches' curves swept and crossed (mitcad#1405).
  kernel/intersection_curve.rs
  # Narrow gaps between bodies that touch: face pairs measured (mitcad#1672).
  kernel/print_gaps.rs
  # Form bodies: the patches of a control cage's limit surface sewn (mitcad#1757).
  kernel/form.rs
  # Fill Cavity: the empty spaces of a body below a cap plane (mitcad#1818).
  kernel/fill_cavity.rs
  # Press Pull continued Straight or Along the walls, tapered (mitcad#1850).
  kernel/press_pull.rs
  # STEP files of a design's component tree (mitcad#1915).
  kernel/step_tree.rs
  # Flex: routes of flexible items, their solids and end ports (mitcad#1713).
  kernel/flex.rs
  # Flex drape: a Flex item let hang (mitcad#1713).
  kernel/flex_drape.rs
  # Surface groups of faces for model_render's edges (mitcad#2148).
  kernel/surface_groups.rs
  # Point Cloud Deviation: closest points on a body's faces (mitcad#2240).
  kernel/point_clouds.rs
  # Minimum Radius: the largest curvature of each face (mitcad#2518).
  kernel/min_radius.rs
  # Sheet faces sampled for an approximate development (mitcad#2442).
  kernel/sheet_grid.rs
  # Continuity Analysis: the continuity across a body's edges (mitcad#2521).
  kernel/edge_continuity.rs
  # Surface quality analyses: curvature and iso curves of faces (mitcad#2517).
  kernel/surface_quality.rs
  # Midsurface: the mid-surface of a thin-walled solid (mitcad#2643).
  kernel/midsurface.rs
  # Solid offsets: a Combine cut's clearance grows its tools (mitcad#2928).
  kernel/solid_offset.rs
  # Check Geometry: what is wrong with a body's B-rep (mitcad#3113).
  kernel/geometry_check.rs
  # Separate pieces of a body: Split Body's Separate Pieces (mitcad#3208).
  kernel/connected_pieces.rs
  # Profile offsets of a solid Extrude or Revolve (mitcad#3211).
  kernel/profile_offset.rs
  # Copies of edges as free curves for Reference Geometry (mitcad#3360).
  kernel/edge_copies.rs
  # Free curves of given geometry: a sketch written to IGES (mitcad#3540).
  kernel/free_curves.rs
  # The order of a split face's pieces: patterns built once (mitcad#3751).
  kernel/piece_order.rs
  # Copies glued onto a body: patterns built once (mitcad#3815).
  kernel/glued_join.rs
  # Symmetry Check: faces by their mirror images in a plane (mitcad#3867).
  kernel/symmetry_check.rs
  # Vertex chamfers: corners of a solid cut off (mitcad#3943).
  kernel/vertex_chamfer.rs
  # Sketches on general cones and cylinders (mitcad#4290).
  kernel/face_rulings.rs
  # Replace face carrying its tangent chain (mitcad#4429).
  kernel/replace_carried.rs
  # Offset of faces carrying its tangent chain (mitcad#4531).
  kernel/offset_carried.rs
  # Knurls (mitcad#4614).
  kernel/knurl.rs
  # Faces narrower than a tolerance taken out of stored bodies (mitcad#4822).
  kernel/sliver_faces.rs
  # Wrap Body: bodies bent round an axis (mitcad#5024).
  kernel/wrap_body.rs
  # Face sets: the edges of a set of a body's faces (mitcad#5629).
  kernel/face_set.rs
  # Flat layers united in their plane: a board's copper (mitcad#5994).
  kernel/flat_union.rs
  # Surface types of faces: Surface Type Analysis (mitcad#5960).
  kernel/surface_types.rs
  # Flatten: faces laid flat as one net (mitcad#6260).
  kernel/flatten.rs
  # Solids given face by face: a board folded along a curved line (mitcad#6787).
  kernel/exact_body.rs
  # Rebuild Surface: faces with fewer control points (mitcad#6976).
  kernel/rebuild_surface.rs
  # The 3D annotations of STEP AP242 files (mitcad#7236).
  kernel/step_annotations.rs
  # Walls measured on a body's exact faces: Print Analysis (mitcad#8036).
  kernel/wall_rays.rs
  # The radius of a rounding read and set: Fillet Radius (mitcad#8202).
  kernel/rounding_radius.rs)
set_target_properties(mitcad_kernel_bridge PROPERTIES
  EXCLUDE_FROM_ALL ON
  EXPORT_COMPILE_COMMANDS OFF)
# mitcad_bridge stays the one library of the C++ side: it compiles the
# kernel's generated sources too, and its users wait for the headers.
get_target_property(mitcad_kernel_bridge_sources mitcad_kernel_bridge SOURCES)
list(FILTER mitcad_kernel_bridge_sources INCLUDE REGEX "\\.cpp$")
get_target_property(mitcad_kernel_bridge_headers mitcad_kernel_bridge INTERFACE_SOURCES)
target_sources(mitcad_bridge
  PRIVATE ${mitcad_kernel_bridge_sources}
  PUBLIC ${mitcad_kernel_bridge_headers})
# The kernel's headers keep their paths, mitcad_bridge/kernel/shape.h: one
# line each that includes the generated header, whose folder has its
# target's name. In front of mitcad_bridge's own headers: a build folder
# from before the split still holds the kernel's there, no longer generated.
set(mitcad_kernel_bridge_forwards "${CMAKE_CURRENT_BINARY_DIR}/kernel_bridge_headers")
set(mitcad_kernel_bridge_folder "/include/mitcad_kernel_bridge/")
foreach(header IN LISTS mitcad_kernel_bridge_headers)
  string(FIND "${header}" "${mitcad_kernel_bridge_folder}" at REVERSE)
  if(at EQUAL -1)
    # rust/cxx.h, the same for both.
    continue()
  endif()
  string(LENGTH "${mitcad_kernel_bridge_folder}" length)
  math(EXPR at "${at} + ${length}")
  string(SUBSTRING "${header}" ${at} -1 path)
  file(CONFIGURE OUTPUT "${mitcad_kernel_bridge_forwards}/mitcad_bridge/${path}"
    CONTENT "#pragma once\n#include \"mitcad_kernel_bridge/${path}\"\n" @ONLY)
endforeach()
target_include_directories(mitcad_bridge BEFORE PUBLIC "${mitcad_kernel_bridge_forwards}")
target_include_directories(mitcad_bridge PUBLIC
  "${CMAKE_CURRENT_BINARY_DIR}/corrosion_generated/cxxbridge/mitcad_kernel_bridge/include")
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/boolean.cpp
  cpp/bridge/boolean.hpp
  cpp/bridge/dressup.cpp
  cpp/bridge/dressup.hpp
  cpp/bridge/exchange.cpp
  cpp/bridge/exchange.hpp
  cpp/bridge/extrude.cpp
  cpp/bridge/extrude.hpp
  cpp/bridge/profile.cpp
  cpp/bridge/profile.hpp
  cpp/bridge/query.cpp
  cpp/bridge/query.hpp
  cpp/bridge/shape.hpp
  cpp/bridge/analysis.cpp
  cpp/bridge/analysis.hpp
  cpp/bridge/datum.cpp
  cpp/bridge/datum.hpp
  # Face operations (F2).
  cpp/bridge/faceops.cpp
  cpp/bridge/faceops.hpp)
# Transforms, patterns, mirrors, combine and primitives (F4).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/transform.cpp
  cpp/bridge/transform.hpp)
# Profile features (F1).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/profile_feature.cpp
  cpp/bridge/profile_feature.hpp)
# Sketch planes and projected geometry (S1).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/sketch_ref.cpp
  cpp/bridge/sketch_ref.hpp)
# Sweeps, lofts, pipes, coils, ribs and webs (F3).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/sweeps.cpp
  cpp/bridge/sweeps.hpp)
# Sketch text (P3).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/text.cpp
  cpp/bridge/text.hpp)
# The result store (P7d).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/persist.cpp
  cpp/bridge/persist.hpp)
# Cancellation inside an operation (P7e).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/cancel.cpp
  cpp/bridge/cancel.hpp)
# Triangle meshes for 3D printing (3MF export, mitcad#13).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/mesh.cpp
  cpp/bridge/mesh.hpp)
# The process's memory against its limits (mitcad#80).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/memory.cpp
  cpp/bridge/memory.hpp)
# Shaded meshes of faces (USDZ export, mitcad#123).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/face_mesh.cpp
  cpp/bridge/face_mesh.hpp)
# Sheet material construction (mitcad#206).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/sheet.cpp
  cpp/bridge/sheet.hpp)
# The faces a run of features made, copied by a pattern.
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/face_copy.cpp
  cpp/bridge/face_copy.hpp)
# The tangent chains of a body's edges and faces, for the hover (mitcad#290).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/tangent_chain.cpp
  cpp/bridge/tangent_chain.hpp)
# Contacts of a new Extrude's tool (mitcad#289).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/contact.cpp
  cpp/bridge/contact.hpp)
# BUILD: the face names of derived parts (mitcad#375).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/build.cpp
  cpp/bridge/build.hpp)
# Contact sets: bodies that stop each other while joints move (mitcad#454).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/motion_contact.cpp
  cpp/bridge/motion_contact.hpp)
# Emboss: profiles wrapped onto cylinders (mitcad#458).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/emboss.cpp
  cpp/bridge/emboss.hpp)
# Thin extrusions along chains of sketch curves (mitcad#463).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/extrude_curves.cpp
  cpp/bridge/extrude_curves.hpp)
# Boundary Fill: the cells tool bodies enclose (mitcad#457).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/boundary_fill.cpp
  cpp/bridge/boundary_fill.hpp)
# Patch, Stitch and Thicken: surface bodies filled, sewn and made solid (mitcad#456).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/surfaces.cpp
  cpp/bridge/surfaces.hpp)
# Surface modelling: surface bodies and their features (mitcad#455).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/surface_sweeps.cpp
  cpp/bridge/surface_sweeps.hpp)
# Surface modelling: Offset Surface, Ruled Surface and Extend (mitcad#455).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/surface_offsets.cpp
  cpp/bridge/surface_offsets.hpp)
# Surface modelling: Trim, Untrim, Unstitch and Reverse Normal (mitcad#455).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/surface_edits.cpp
  cpp/bridge/surface_edits.hpp)
# Plastic part features: the bands of lips and grooves (mitcad#459).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/plastic.cpp
  cpp/bridge/plastic.hpp)
# Drawings: views with hidden lines removed and round holes (mitcad#471).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/drawing.cpp
  cpp/bridge/drawing.hpp)

# Gears: toothed profiles swept along their axis or ruled to an apex (mitcad#472).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/gear.cpp
  cpp/bridge/gear.hpp)

# Surface modelling: Blend, Boundary, Match and Fair Surface (mitcad#455).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/surface_fills.cpp
  cpp/bridge/surface_fills.hpp)

# Faces moved by a rigid motion (mitcad#343).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/move_faces.cpp
  cpp/bridge/move_faces.hpp)

# A planar face of a body extruded as a profile (mitcad#535).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/face_extrude.cpp
  cpp/bridge/face_extrude.hpp)

# A planar face of a body revolved as a profile (mitcad#539).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/face_revolve.cpp
  cpp/bridge/face_revolve.hpp)
# Display meshes kept in the result store (mitcad#858).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/display_mesh.cpp
  cpp/bridge/display_mesh.hpp)
# C++ exceptions under bridge calls as errors: the trycatch every bridge
# includes, and the test's probe (mitcad#937).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/trycatch.hpp
  cpp/bridge/exception_probe.cpp
  cpp/bridge/exception_probe.hpp)
# A Fillet's or Chamfer's picked edges as polylines, kept with its result
# (mitcad#957).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/input_edges.cpp
  cpp/bridge/input_edges.hpp)
# Dogbones: the relief cylinders at a body's inside corners (mitcad#1011).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/dogbone.cpp
  cpp/bridge/dogbone.hpp)
# Topology counts for Physical Properties (mitcad#1095).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/topology.cpp
  cpp/bridge/topology.hpp)
# Outlines of faces seen along a direction: Project of a curved face (mitcad#1265).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/face_outline.cpp
  cpp/bridge/face_outline.hpp)
# The assembly structure of STEP files (mitcad#1274).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/file_structure.cpp
  cpp/bridge/file_structure.hpp)
# Repeated parts: bodies equal up to a rigid motion (mitcad#1277).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/repeated_parts.cpp
  cpp/bridge/repeated_parts.hpp)
# Intersection curves: two sketches' curves swept and crossed (mitcad#1405).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/intersection_curve.cpp
  cpp/bridge/intersection_curve.hpp)
# model_render's ray-traced picture through mitcad-cli (mitcad#1489).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/mcp_raytrace.hpp)
# Narrow gaps between bodies that touch: face pairs measured (mitcad#1672).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/print_gaps.cpp
  cpp/bridge/print_gaps.hpp)
# Form bodies: the patches of a control cage's limit surface sewn (mitcad#1757).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/form.cpp
  cpp/bridge/form.hpp)
# Fill Cavity: the empty spaces of a body below a cap plane (mitcad#1818).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/fill_cavity.cpp
  cpp/bridge/fill_cavity.hpp)
# Press Pull continued Straight or Along the walls, tapered (mitcad#1850).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/press_pull.cpp
  cpp/bridge/press_pull.hpp)
# STEP files of a design's component tree (mitcad#1915).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/step_tree.cpp
  cpp/bridge/step_tree.hpp)
# Flex: routes of flexible items, their solids and end ports (mitcad#1713).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/flex.cpp
  cpp/bridge/flex.hpp)
# Flex drape: a Flex item let hang, its chain and its nodes (mitcad#1713).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/flex_drape.cpp
  cpp/bridge/flex_drape.hpp)
# Surface groups of faces for model_render's edges (mitcad#2148).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/surface_groups.cpp
  cpp/bridge/surface_groups.hpp)
# Point Cloud Deviation: closest points on a body's faces (mitcad#2240).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/point_clouds.cpp
  cpp/bridge/point_clouds.hpp)
# Minimum Radius: the largest curvature of each face (mitcad#2518).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/min_radius.cpp
  cpp/bridge/min_radius.hpp)
# Sheet faces sampled for an approximate development (mitcad#2442).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/sheet_grid.cpp
  cpp/bridge/sheet_grid.hpp)
# Continuity Analysis: the continuity across a body's edges (mitcad#2521).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/edge_continuity.cpp
  cpp/bridge/edge_continuity.hpp)
# Surface quality analyses: curvature and iso curves of faces (mitcad#2517).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/surface_quality.cpp
  cpp/bridge/surface_quality.hpp)
# Midsurface: the mid-surface of a thin-walled solid (mitcad#2643).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/midsurface.cpp
  cpp/bridge/midsurface.hpp)
# Solid offsets: a Combine cut's clearance grows its tools (mitcad#2928).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/solid_offset.cpp
  cpp/bridge/solid_offset.hpp)
# Check Geometry: what is wrong with a body's B-rep (mitcad#3113).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/geometry_check.cpp
  cpp/bridge/geometry_check.hpp)
# Separate pieces of a body: Split Body's Separate Pieces (mitcad#3208).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/connected_pieces.cpp
  cpp/bridge/connected_pieces.hpp)
# Profile offsets of a solid Extrude or Revolve (mitcad#3211).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/profile_offset.cpp
  cpp/bridge/profile_offset.hpp)
# Copies of edges as free curves for Reference Geometry (mitcad#3360).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/edge_copies.cpp
  cpp/bridge/edge_copies.hpp)
# Free curves of given geometry: a sketch written to IGES (mitcad#3540).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/free_curves.cpp
  cpp/bridge/free_curves.hpp)
# The order of a split face's pieces: patterns built once (mitcad#3751).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/piece_order.cpp
  cpp/bridge/piece_order.hpp)
# Copies glued onto a body: patterns built once (mitcad#3815).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/glued_join.cpp
  cpp/bridge/glued_join.hpp)
# Symmetry Check: faces by their mirror images in a plane (mitcad#3867).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/symmetry_check.cpp
  cpp/bridge/symmetry_check.hpp)
# Vertex chamfers: corners of a solid cut off (mitcad#3943).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/vertex_chamfer.cpp
  cpp/bridge/vertex_chamfer.hpp)
# Sketches on general cones and cylinders (mitcad#4290).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/face_rulings.cpp
  cpp/bridge/face_rulings.hpp)
# Replace face carrying its tangent chain (mitcad#4429).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/replace_carried.cpp
  cpp/bridge/replace_carried.hpp)
# Offset of faces carrying its tangent chain (mitcad#4531).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/offset_carried.cpp
  cpp/bridge/offset_carried.hpp)
# Knurls (mitcad#4614).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/knurl.cpp
  cpp/bridge/knurl.hpp)
# Faces narrower than a tolerance taken out of stored bodies (mitcad#4822).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/sliver_faces.cpp
  cpp/bridge/sliver_faces.hpp)
# Wrap Body: bodies bent round an axis (mitcad#5024).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/wrap_body.cpp
  cpp/bridge/wrap_body.hpp)
# Face sets: the edges of a set of a body's faces (mitcad#5629).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/face_set.cpp
  cpp/bridge/face_set.hpp)
# The check before mitcad-cli replaces a design file (mitcad#5703).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/design_write_guard.hpp)
# Flat layers united in their plane: a board's copper (mitcad#5994).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/flat_union.cpp
  cpp/bridge/flat_union.hpp)

# Surface types of faces: Surface Type Analysis (mitcad#5960).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/surface_types.cpp
  cpp/bridge/surface_types.hpp)

# Flatten: faces laid flat as one net (mitcad#6260).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/flatten.cpp
  cpp/bridge/flatten.hpp)

# Solids given face by face: a board folded along a curved line (mitcad#6787).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/exact_body.cpp
  cpp/bridge/exact_body.hpp)

# Rebuild Surface: faces with fewer control points (mitcad#6976).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/rebuild_surface.cpp
  cpp/bridge/rebuild_surface.hpp)

# The 3D annotations of STEP AP242 files (mitcad#7236).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/step_annotations.cpp
  cpp/bridge/step_annotations.hpp)
# Walls measured on a body's exact faces: Print Analysis (mitcad#8036).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/wall_rays.cpp
  cpp/bridge/wall_rays.hpp)
# The radius of a rounding read and set: Fillet Radius (mitcad#8202).
target_sources(mitcad_bridge PRIVATE
  cpp/bridge/rounding_radius.cpp
  cpp/bridge/rounding_radius.hpp)
if(WIN32)
  # The page files' setting in the registry (mitcad#7468, memory.cpp).
  target_link_libraries(mitcad_bridge PRIVATE advapi32)
endif()
target_include_directories(mitcad_bridge PUBLIC cpp)
# What corrosion_add_cxxbridge links for a CRATE that Corrosion imported
# (mitcad#792): the bridge with the Rust library, both ways.
if(MITCAD_RUST_LINK_ONLY)
  # The Rust library by its file at the links only (2.12.2026, the check
  # pipeline's R6; with mold and Ninja, the top-level CMakeLists.txt):
  # linked as Corrosion's imported target, every C++ object of the bridge,
  # the application, mitcad-cli and ten test programs waited for the whole
  # cargo build (an order-only dependency on cargo-build_mitcad_ffi), though
  # they need only the cxxbridge headers. Here only the link edges depend on
  # the library's file (INTERFACE_LINK_DEPENDS; Ninja builds it through the
  # cargo build that produces it), so the objects compile beside the cargo
  # build. mold resolves the bridge and the library in any order.
  # Corrosion sets the location at the end of this directory (deferred):
  # read at generation.
  set(mitcad_ffi_file "$<TARGET_PROPERTY:mitcad_ffi-static,IMPORTED_LOCATION>")
  get_target_property(mitcad_ffi_native mitcad_ffi-static INTERFACE_LINK_LIBRARIES)
  get_target_property(mitcad_ffi_options mitcad_ffi-static INTERFACE_LINK_OPTIONS)
  add_library(mitcad_ffi_archive INTERFACE)
  target_link_libraries(mitcad_ffi_archive INTERFACE "${mitcad_ffi_file}" mitcad_bridge)
  if(mitcad_ffi_native)
    target_link_libraries(mitcad_ffi_archive INTERFACE ${mitcad_ffi_native})
  endif()
  if(mitcad_ffi_options)
    target_link_options(mitcad_ffi_archive INTERFACE ${mitcad_ffi_options})
  endif()
  set_property(TARGET mitcad_ffi_archive PROPERTY INTERFACE_LINK_DEPENDS "${mitcad_ffi_file}")
  target_link_libraries(mitcad_bridge PRIVATE mitcad_ffi_archive)
  get_target_property(mitcad_ffi_links mitcad_ffi INTERFACE_LINK_LIBRARIES)
  list(TRANSFORM mitcad_ffi_links REPLACE "^mitcad_ffi-static$" mitcad_ffi_archive)
  set_property(TARGET mitcad_ffi PROPERTY INTERFACE_LINK_LIBRARIES ${mitcad_ffi_links})
  message(STATUS "The Rust library is linked by its file; the C++ objects compile beside its cargo build")
else()
  target_link_libraries(mitcad_bridge PRIVATE mitcad_ffi-static)
  target_link_libraries(mitcad_ffi-static INTERFACE mitcad_bridge)
endif()
target_link_libraries(mitcad_bridge PUBLIC mitcad_geometry)
# The bridge and the Rust library call each other, and a single-pass
# linker takes from each archive only what the archives before it asked
# for: list them three times instead of twice (an optimised Rust build
# pulls in bridge code only on the second round).
set_property(TARGET mitcad_bridge PROPERTY LINK_INTERFACE_MULTIPLICITY 3)
# Analysis and comparison with STEP files (kernel/analysis.rs).
target_link_libraries(mitcad_bridge PRIVATE mitcad_geometry_analysis)
# Import and export of files (kernel/exchange.rs).
target_link_libraries(mitcad_bridge PRIVATE mitcad_geometry_io)
# The Rust library, the bridge and the geometry layers as one shared library
# for the test programs and mitcad-cli (mitcad#2042, cmake/SharedCore.cmake).
if(MITCAD_SHARED_CORE)
  mitcad_add_shared_core()
endif()

if(BUILD_TESTING)
  # The bridge's C++ tests in one bundle (mitcad#2497, cmake/TestBundles.cmake):
  # each ctest runs one test of test_core_bridge in a process of its own
  # (`test_core_bridge <test> [arguments]`); a test is registered in
  # tests/bundled/<test file's stem>.cmake, included below. The corpus
  # programs (test_brep_import, test_exchange, test_f3d_import) stay programs
  # of their own: tools and UI tests run them by name.
  mitcad_add_test_bundle(test_core_bridge)
  target_link_libraries(test_core_bridge PRIVATE mitcad_ffi mitcad_geometry mitcad_geometry_analysis)
  mitcad_include_bundled_tests("${CMAKE_CURRENT_SOURCE_DIR}/tests/bundled")

  # .f3d body import: Rust reads and converts, C++ builds with OCCT. The
  # corpus run reads MITCAD_F3D_CORPUS (default ~/f3d-corpus) and is skipped
  # when the corpus is missing. It builds every 10th body to stay quick in
  # debug builds; core/f3d/CORPUS_REPORT.md describes the full run.
  # The corpus runs import their files in child processes, several at once
  # (mitcad#70, tests/parallel_runs.hpp); mitcad_run_parallel runs a list of
  # commands that way (the FreeCAD corpus, tools/cli/fcstd-corpus.cmake).
  add_library(mitcad_parallel_runs STATIC tests/parallel_runs.cpp tests/parallel_runs.hpp)
  target_include_directories(mitcad_parallel_runs PUBLIC tests)
  target_link_libraries(mitcad_parallel_runs PRIVATE mitcad_warnings mitcad_test_time_scale)
  find_package(Threads REQUIRED)
  target_link_libraries(mitcad_parallel_runs PUBLIC Threads::Threads)
  add_executable(mitcad_run_parallel tests/run_parallel.cpp)
  target_link_libraries(mitcad_run_parallel PRIVATE mitcad_parallel_runs mitcad_warnings mitcad_test_time_scale)
  add_test(NAME core.parallel_runs COMMAND mitcad_run_parallel --self-test)

  add_executable(test_brep_import tests/test_brep_import.cpp)
  target_link_libraries(test_brep_import PRIVATE mitcad_ffi mitcad_geometry mitcad_parallel_runs mitcad_warnings)
  add_test(NAME core.brep_import COMMAND test_brep_import)
  add_test(NAME f3d.corpus_occt COMMAND test_brep_import --corpus --every 10 --min-valid 99)
  set_tests_properties(f3d.corpus_occt PROPERTIES SKIP_RETURN_CODE 77)
  # The display meshes of the newer documents (core/f3d/OGS_FORMAT.md)
  # against the built bodies: each must match a body with as many faces and
  # the same bounding box, and their volumes must agree within 1 %.
  add_test(NAME f3d.corpus_meshes COMMAND test_brep_import --corpus --meshes 1)
  set_tests_properties(f3d.corpus_meshes PROPERTIES SKIP_RETURN_CODE 77)

  # Base features, import and export with OCCT (files go to the build
  # directory). The corpus run imports the .f3d files bodies only, as
  # mitcad-cli import-f3d does; it is skipped when the corpus is missing.
  # Every 10th file keeps it near 20 s in debug builds (all files: about
  # 6 min, building the bodies takes most of it).
  add_executable(test_exchange tests/test_exchange.cpp)
  target_link_libraries(test_exchange PRIVATE mitcad_ffi mitcad_geometry mitcad_geometry_io mitcad_parallel_runs mitcad_warnings)
  # The print plate test reads a 3MF's deflated model part (mitcad#1567).
  find_package(ZLIB REQUIRED)
  target_link_libraries(test_exchange PRIVATE ZLIB::ZLIB)
  add_test(NAME core.exchange COMMAND test_exchange "${CMAKE_CURRENT_BINARY_DIR}/exchange-files")
  add_test(NAME f3d.corpus_import COMMAND test_exchange --corpus --every 10 --min-valid 97)
  set_tests_properties(f3d.corpus_import PROPERTIES SKIP_RETURN_CODE 77)

  # .f3d import with the timeline (T1). The corpus run (--corpus), which
  # imports every design under MITCAD_F3D_CORPUS (default ~/f3d-corpus) and
  # prints the coverage, is run by hand (core/import/README.md): the
  # designs' items are checked by f3d.corpus_designs.
  add_executable(test_f3d_import tests/test_f3d_import.cpp)
  target_link_libraries(test_f3d_import PRIVATE mitcad_ffi mitcad_geometry mitcad_geometry_io mitcad_parallel_runs mitcad_warnings)
  add_test(NAME core.f3d_import COMMAND test_f3d_import "${CMAKE_CURRENT_BINARY_DIR}/f3d-import-files")
  # The reference lofts and sweeps (route A of T0b): reference models kept
  # outside the repository under MITCAD_F3D_MODELS (default ~/f3d-models;
  # each an .f3d and its dump), replayed and compared with the volumes of
  # the bodies stored in the files, and imported from the files' own
  # streams (mitcad#34); skipped without them.
  add_test(NAME f3d.models_loft COMMAND test_f3d_import --models)
  # Labelled corpus: the test runner hands it its models' times and plans
  # its children as the corpus tests' (tools/testrun, mitcad#832).
  set_tests_properties(f3d.models_loft PROPERTIES SKIP_RETURN_CODE 77 LABELS corpus)

  # Cargo runs with the toolchain Corrosion builds with, as the build does.
  # Without RUSTUP_TOOLCHAIN this cargo, which is not a rustup proxy, calls
  # rustc through the proxy in each dependency's source directory, and
  # rustup then follows the rust-toolchain.toml that crates such as quote and
  # proc-macro2 ship: it installs rust-src there, concurrently from parallel
  # compiles, which fails the test.
  set(cargo_test_environment "RUSTC=${Rust_COMPILER_CACHED}")
  if(Rust_TOOLCHAIN)
    list(APPEND cargo_test_environment "RUSTUP_TOOLCHAIN=${Rust_TOOLCHAIN}")
  endif()
  # The linker of the crates' test builds on Linux (mitcad#2844): about 40
  # test binaries of a few hundred MB each, every one linked with all its
  # dependencies. mold (tools/dev-env/install-mold.sh puts the pinned one in
  # ~/.local/opt/mold), else the system's lld, else the toolchain's default
  # (rust-lld on x86-64 since Rust 1.90, GNU ld on aarch64). The C compiler
  # rustc links through takes -fuse-ld=<kind>, the last one given winning
  # over rustc's own, and -B<folder> where ld.<kind> is not on PATH. Only
  # the test builds and doctests below get it (RUSTFLAGS, RUSTDOCFLAGS in
  # their environment, after a RUSTFLAGS of the configure's environment);
  # Corrosion's library builds, and so the packages, are unchanged: they
  # build static libraries that the C++ linker links.
  set(MITCAD_RUST_TEST_LINKER "auto" CACHE STRING
    "Linker of the crates' test builds on Linux: auto (mold, else lld, else the toolchain's default), mold, lld or default")
  set_property(CACHE MITCAD_RUST_TEST_LINKER PROPERTY STRINGS auto mold lld default)
  set(cargo_test_link_flags "")
  if(CMAKE_HOST_SYSTEM_NAME STREQUAL "Linux" AND NOT MITCAD_RUST_TEST_LINKER STREQUAL "default")
    if(MITCAD_RUST_TEST_LINKER STREQUAL "auto")
      set(kinds mold lld)
    else()
      set(kinds ${MITCAD_RUST_TEST_LINKER})
    endif()
    foreach(kind IN LISTS kinds)
      find_program(MITCAD_LD_${kind} NAMES ld.${kind} HINTS "$ENV{HOME}/.local/opt/${kind}/bin"
                   DOC "ld.${kind} for the crates' test builds")
      if(NOT MITCAD_LD_${kind})
        continue()
      endif()
      # A system folder is on PATH, where the compiler looks too. Elsewhere
      # the folder of the program itself when it has ld.<kind> too (mold's
      # bin/), rather than a folder of links to many tools (~/.local/bin),
      # whose other programs -B would put ahead of the system's.
      get_filename_component(folder "${MITCAD_LD_${kind}}" DIRECTORY)
      set(search "")
      if(NOT folder MATCHES "^(/usr/local/bin|/usr/bin|/bin)$")
        get_filename_component(real "${MITCAD_LD_${kind}}" REALPATH)
        get_filename_component(real "${real}" DIRECTORY)
        if(EXISTS "${real}/ld.${kind}")
          set(folder "${real}")
        endif()
        set(search " -C link-arg=-B${folder}/")
      endif()
      if(folder MATCHES " ")
        message(STATUS "Rust test builds: ${MITCAD_LD_${kind}} is not used, its folder's path has a space")
        continue()
      endif()
      set(cargo_test_link_flags "-C link-arg=-fuse-ld=${kind}${search}")
      message(STATUS "Rust test builds link with ${MITCAD_LD_${kind}}")
      break()
    endforeach()
    if(NOT cargo_test_link_flags AND MITCAD_RUST_TEST_LINKER STREQUAL "auto")
      message(STATUS "Rust test builds link with the toolchain's default linker (no ld.mold or ld.lld found)")
    elseif(NOT cargo_test_link_flags)
      message(WARNING "MITCAD_RUST_TEST_LINKER=${MITCAD_RUST_TEST_LINKER}: no usable ld.${MITCAD_RUST_TEST_LINKER} found; "
                      "the Rust test builds link with the toolchain's default linker")
    endif()
  endif()
  if(cargo_test_link_flags)
    string(STRIP "$ENV{RUSTFLAGS} ${cargo_test_link_flags}" flags)
    string(STRIP "$ENV{RUSTDOCFLAGS} ${cargo_test_link_flags}" doc_flags)
    list(APPEND cargo_test_environment "RUSTFLAGS=${flags}" "RUSTDOCFLAGS=${doc_flags}")
  endif()
  # Incremental compilation of the debug test builds (below).
  option(MITCAD_CARGO_TEST_INCREMENTAL "Compile the crates' debug test builds incrementally" ON)
  # cargo's folder of each profile's test builds: cargo-test in the build
  # folder, or the profile's own under MITCAD_CARGO_TARGET_DIR (the
  # top-level CMakeLists.txt). The lists of test binaries stay in cargo-test.
  foreach(profile debug release)
    if(MITCAD_CARGO_TARGET_ROOT)
      set(cargo_target_${profile} "${MITCAD_CARGO_TARGET_ROOT}/test-${profile}")
    else()
      set(cargo_target_${profile} "${CMAKE_CURRENT_BINARY_DIR}/cargo-test")
    endif()
  endforeach()

  # The crates' tests (mitcad#101). A fixture per profile builds the test
  # binaries of every crate in one cargo run, core.cargo_build (debug) and
  # core.cargo_build_release: cargo's lock on its target directory is taken
  # once and the crates compile in parallel, where a cargo test per crate
  # waited for the others' builds. The tests then run the binaries directly
  # (cargo-tests.cmake), at the same time, and core.doctests and
  # core.doctests_release run the documentation tests.
  #
  # mitcad_cargo_test(<name> <package> [RELEASE] [READS <path>...] [PARTS <part> <filter>...]):
  # the ctest <name> runs the package's tests (RELEASE: optimised; the
  # tests of an integration test binary, tests/<group>/main.rs and its
  # modules, each in a process of its own, mitcad#2496). With
  # PARTS, <name>.<part> runs the tests whose names contain <filter>,
  # <name>.rest the others, and <name>.parts checks that the parts together
  # hold each of the package's tests exactly once (a new module goes to the
  # rest until it gets a part of its own).
  # READS: what the tests open at run time outside core/ (through
  # CARGO_MANIFEST_DIR), relative to the repository's root, as the tests'
  # REQUIRED_FILES: a scoped check then runs them when such a file alone
  # changed (tools/ctest-fingerprints.py, which finds include_str! by
  # itself; mitcad#6474). A folder counts with every file under it but its
  # Markdown documents, which <folder>/*.md names. The light check
  # crate-reads finds a read that is not declared here.
  function(mitcad_cargo_test name package)
    cmake_parse_arguments(PARSE_ARGV 2 arg "RELEASE" "" "PARTS;READS")
    set(reads)
    foreach(read IN LISTS arg_READS)
      set(found "${PROJECT_SOURCE_DIR}/${read}")
      if(read MATCHES "[*]")
        file(GLOB found CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/${read}")
      elseif(NOT EXISTS "${found}")
        set(found)
      endif()
      if(NOT found)
        message(FATAL_ERROR "mitcad_cargo_test(${name}): READS ${read} does not exist")
      endif()
      list(APPEND reads ${found})
    endforeach()
    set(profile debug)
    if(arg_RELEASE)
      set(profile release)
    endif()
    set_property(GLOBAL APPEND PROPERTY MITCAD_CARGO_TESTS_${profile} ${package})
    # TEST_NAME gives each ctest a temporary folder of its own on Windows
    # (cargo-tests.cmake, mitcad#1017).
    set(run "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-${profile}.tsv"
            "-DTEST_NAME=${name}" -P "${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake" --)
    if(NOT arg_PARTS)
      add_test(NAME ${name} COMMAND ${run} run ${package})
      set(tests ${name})
    else()
      set(tests)
      set(filters)
      set(skips)
      while(arg_PARTS)
        list(POP_FRONT arg_PARTS part filter)
        add_test(NAME ${name}.${part} COMMAND ${run} run ${package} "${filter}")
        list(APPEND tests ${name}.${part})
        list(APPEND filters "${filter}")
        list(APPEND skips --skip "${filter}")
      endwhile()
      add_test(NAME ${name}.rest COMMAND ${run} run ${package} ${skips})
      add_test(NAME ${name}.parts COMMAND ${run} parts ${package} ${filters})
      list(APPEND tests ${name}.rest ${name}.parts)
    endif()
    set_tests_properties(${tests} PROPERTIES FIXTURES_REQUIRED cargo_tests_${profile})
    if(reads)
      set_tests_properties(${tests} PROPERTIES REQUIRED_FILES "${reads}")
    endif()
  endfunction()

  mitcad_cargo_test(core.model mitcad-model
    READS app/browser/DocumentSnapshot.hpp)
  # Commands above the MitCad model that nothing in the model calls (docs/development.md).
  mitcad_cargo_test(core.model_commands mitcad-model-commands)
  # CAM's commands above the model (mitcad#6409).
  mitcad_cargo_test(core.model_cam mitcad-model-cam)
  # The general sketch below the model's core (mitcad#780).
  mitcad_cargo_test(core.sketch mitcad-sketch)
  # The Kernel trait and the base data below the model, and the mock
  # kernel's crate (mitcad#777).
  mitcad_cargo_test(core.model_base mitcad-model-base
    READS app/framework/ModelMessageTemplates.cpp docs/user-guide/*.md)
  mitcad_cargo_test(core.model_testkit mitcad-model-testkit)
  # Taken out of the model (mitcad#6408).
  mitcad_cargo_test(core.model_leaves mitcad-model-leaves
    READS tools/libraries/profiles/linear-belts.json)
  # The JSON api above the model (mitcad#777).
  mitcad_cargo_test(core.model_api mitcad-model-api)
  # The drawing layout and writers above the model (mitcad#777).
  mitcad_cargo_test(core.model_drawing mitcad-model-drawing)
  # BUILD planning (core/model-build) and the comparison of two designs
  # (core/model-diff) have no tests of their own and no test binary
  # (`test = false`, mitcad#831): their tests are core.model.build-* and
  # core.model.files-designs.
  # The model's tests through the JSON api, a small crate per area
  # (mitcad#777, core/model-tests/README.md).
  mitcad_cargo_test(core.model.api mitcad-model-tests-api
    READS tools/cli/tests tools/ui-scripts/drafting-dynamic-door.dxf)
  mitcad_cargo_test(core.model.appearance mitcad-model-tests-appearance)
  mitcad_cargo_test(core.model.analysis mitcad-model-tests-analysis)
  mitcad_cargo_test(core.model.sketch mitcad-model-tests-sketch)
  mitcad_cargo_test(core.model.sketch-refs mitcad-model-tests-sketch-refs)
  mitcad_cargo_test(core.model.features-profile mitcad-model-tests-features-profile)
  mitcad_cargo_test(core.model.features-solid mitcad-model-tests-features-solid)
  mitcad_cargo_test(core.model.parts mitcad-model-tests-parts)
  mitcad_cargo_test(core.model.sheet mitcad-model-tests-sheet)
  mitcad_cargo_test(core.model.assembly mitcad-model-tests-assembly)
  mitcad_cargo_test(core.model.joints mitcad-model-tests-joints)
  mitcad_cargo_test(core.model.links mitcad-model-tests-links)
  mitcad_cargo_test(core.model.drawing mitcad-model-tests-drawing)
  mitcad_cargo_test(core.model.drawing-views mitcad-model-tests-drawing-views)
  mitcad_cargo_test(core.model.print mitcad-model-tests-print READS tools/libraries/print-library)
  mitcad_cargo_test(core.model.files mitcad-model-tests-files)
  mitcad_cargo_test(core.model.build-frames mitcad-model-tests-build-frames)
  mitcad_cargo_test(core.model.build-timber mitcad-model-tests-build-timber)
  # The imports' tests that need the whole model and its api (mitcad#831).
  mitcad_cargo_test(core.model.imports mitcad-model-tests-imports)
  # The slowest crates above split by topic, so that cargo compiles them in
  # parallel (mitcad#2867, core/model-tests/README.md).
  mitcad_cargo_test(core.model.features-patterns mitcad-model-tests-features-patterns)
  mitcad_cargo_test(core.model.features-construction mitcad-model-tests-features-construction)
  mitcad_cargo_test(core.model.features-flex mitcad-model-tests-features-flex)
  mitcad_cargo_test(core.model.features-surface mitcad-model-tests-features-surface)
  mitcad_cargo_test(core.model.features-extrude mitcad-model-tests-features-extrude)
  mitcad_cargo_test(core.model.features-sweep mitcad-model-tests-features-sweep)
  mitcad_cargo_test(core.model.features-curves mitcad-model-tests-features-curves)
  mitcad_cargo_test(core.model.features-holes mitcad-model-tests-features-holes)
  mitcad_cargo_test(core.model.files-exchange mitcad-model-tests-files-exchange)
  mitcad_cargo_test(core.model.files-formats mitcad-model-tests-files-formats)
  mitcad_cargo_test(core.model.files-designs mitcad-model-tests-files-designs)
  mitcad_cargo_test(core.model.sketch-offset mitcad-model-tests-sketch-offset)
  mitcad_cargo_test(core.model.sketch-edit mitcad-model-tests-sketch-edit)
  mitcad_cargo_test(core.model.sketch-constraints mitcad-model-tests-sketch-constraints)
  mitcad_cargo_test(core.model.sketch-curves mitcad-model-tests-sketch-curves)
  mitcad_cargo_test(core.model.sketch-patterns mitcad-model-tests-sketch-patterns)
  mitcad_cargo_test(core.model.sketch-points mitcad-model-tests-sketch-points)
  mitcad_cargo_test(core.model.sketch-text mitcad-model-tests-sketch-text)
  # The assembly tests again with recompute workers (mitcad#842):
  # MITCAD_RECOMPUTE_WORKERS makes every document's recomputes evaluate
  # independent components' features ahead, and the tests must pass as with
  # one thread. TEST_NAME keeps its temporary folder on Windows apart from
  # that of core.model.assembly, which runs the same binary with the same
  # arguments at the same time (mitcad#1017).
  add_test(NAME core.model.assembly.workers
           COMMAND "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-debug.tsv"
                   "-DTEST_NAME=core.model.assembly.workers"
                   -P "${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake" -- run mitcad-model-tests-assembly)
  set_tests_properties(core.model.assembly.workers PROPERTIES FIXTURES_REQUIRED cargo_tests_debug
                       ENVIRONMENT "MITCAD_RECOMPUTE_WORKERS=4")
  # Parameter expressions and the print settings' key map, crates below
  # the model (mitcad#777).
  mitcad_cargo_test(core.expr mitcad-expr)
  mitcad_cargo_test(core.print-keys mitcad-print-keys)
  # Slicers' print settings in real 3MF projects under MITCAD_3MF_CORPUS
  # (mitcad#640; core/model-tests/print/src/print_files_corpus.rs, an ignored
  # test that core.model.print leaves out): each project an index.tsv lists
  # imported as the application imports it, checked against its row,
  # exported in the same dialect and read back; its meshes imported as
  # File > Import imports a 3MF file (mitcad#2156); skipped without the corpus.
  add_test(NAME 3mf.corpus
    COMMAND "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-debug.tsv"
            "-DTEST_NAME=3mf.corpus"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake" -- run mitcad-model-tests-print print_files_corpus:: --ignored
            --nocapture)
  set_tests_properties(3mf.corpus PROPERTIES FIXTURES_REQUIRED cargo_tests_debug
    SKIP_REGULAR_EXPRESSION "3mf corpus: skipped")

  # The .f3d import on synthetic dumps with the mock kernel (T1).
  mitcad_cargo_test(core.import mitcad-import)
  # The crates split from the replay (mitcad#785): the .solidcraft import
  # on the reader's test designs with the mock kernel; the replay's core
  # (its unit tests; the replay's own tests are core.import's) and its
  # families: sheet metal (its unit tests), joints (the rules that need no
  # replay, mitcad#4985); primitives has none and no test binary
  # (`test = false`, mitcad#831).
  mitcad_cargo_test(core.import-solidcraft mitcad-import-solidcraft)
  mitcad_cargo_test(core.import-replay mitcad-import-replay)
  mitcad_cargo_test(core.import-sheet mitcad-import-sheet)
  mitcad_cargo_test(core.import-joints mitcad-import-joints)
  # The appearances family (mitcad#791).
  mitcad_cargo_test(core.import-appearances mitcad-import-appearances)
  # The imports' crates split from mitcad-import (mitcad#775): what they
  # share, IFC, .rvt (its corpus tests read MITCAD_RVT_CORPUS and skip
  # without it; one test per project, which reads it once and runs every
  # check of it, mitcad#6058) and FreeCAD documents, with the mock kernel.
  mitcad_cargo_test(core.import-base mitcad-import-base)
  mitcad_cargo_test(core.import-ifc mitcad-import-ifc)
  mitcad_cargo_test(core.import-rvt mitcad-import-rvt)
  mitcad_cargo_test(core.import-fcstd mitcad-import-fcstd)

  mitcad_cargo_test(core.solver mitcad-solver)

  # The .f3d reader; its corpus test reads MITCAD_F3D_CORPUS (default
  # ~/f3d-corpus) and skips when the corpus is missing.
  mitcad_cargo_test(core.f3d mitcad-f3d RELEASE)
  # The crates split off the .f3d reader (mitcad#776). The dump IR.
  mitcad_cargo_test(core.dump mitcad-dump RELEASE)
  # The ASM part.
  mitcad_cargo_test(core.asm mitcad-asm RELEASE)
  # The names of B-rep entities.
  mitcad_cargo_test(core.f3d-names mitcad-f3d-names RELEASE)
  # The document of the file, and the design segment.
  mitcad_cargo_test(core.f3d-file mitcad-f3d-file RELEASE)
  mitcad_cargo_test(core.f3d-design mitcad-f3d-design RELEASE)
  # The streams, records and sketches of the design segment (mitcad#779).
  mitcad_cargo_test(core.f3d-decode mitcad-f3d-decode RELEASE)

  mitcad_cargo_test(core.dxf mitcad-dxf)

  # Version history (P12b): commits, history and older versions in
  # temporary git repositories, checked with the system's git where it is
  # installed. In parts by module: remote repositories, sync, libraries,
  # the edit locks (mitcad#89; once their module is there), and the rest.
  set(vcs_parts remote tests::remote:: sync tests::sync:: library tests::library::)
  if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/vcs/src/tests/locks.rs")
    list(APPEND vcs_parts locks tests::locks::)
  endif()
  mitcad_cargo_test(core.vcs mitcad-vcs READS tools/libraries/profiles/timber-fasteners.json PARTS ${vcs_parts})

  # The zip container shared by the .f3d and .FCStd readers, and the
  # FreeCAD reader on hand-made documents (no OCCT).
  foreach(crate zip freecad)
    mitcad_cargo_test(core.${crate} mitcad-${crate})
  endforeach()

  # Automatic updates (mitcad#9): manifests and downloads signed with keys
  # made in the test (valid, tampered, the wrong key, older versions,
  # pre-releases), and the release tool; no network.
  mitcad_cargo_test(core.update mitcad-update)

  # Licences, bans and sources need no network; advisories are checked by
  # tools/check-dependencies.sh, which fetches the advisory database.
  find_program(CARGO_DENY cargo-deny HINTS "$ENV{HOME}/.cargo/bin" "$ENV{USERPROFILE}/.cargo/bin")
  if(CARGO_DENY)
    add_test(NAME core.dependencies
      COMMAND "${CARGO_DENY}" --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml"
              check licenses bans sources)
    set_tests_properties(core.dependencies PROPERTIES ENVIRONMENT "${cargo_test_environment}")
  else()
    message(STATUS "cargo-deny not found; dependency policy test skipped")
  endif()

  # The 3MF writer and reader (mitcad#13; no OCCT).
  mitcad_cargo_test(core.3mf mitcad-3mf)

  # The .ipt reader (mitcad#60) on files made in the tests (no OCCT).
  mitcad_cargo_test(core.ipt mitcad-ipt RELEASE)

  # MCP stdio framing and discovery, with a mock document backend (mitcad#124);
  # also model_import's private file of inline bytes and its live plan,
  # which the bridges call (mitcad#4433).
  mitcad_cargo_test(core.mcp mitcad-mcp)
  # The bridges' crates (mitcad-ffi-bridges, core/ffi, and those it is split
  # into, core/ffi-kernel, -queries, -commands and -imports) have no ctest
  # here and no test binary (mitcad#4433, core/ffi/Cargo.toml): their
  # programs link only with the C++ bridge, the geometry library and OCCT,
  # which the crates' test builds do not wait for. Their logic with unit tests lives in
  # the crates below it, tested above.

  # The USDZ writer and its checking reader (mitcad#123; no OCCT).
  mitcad_cargo_test(core.usdz mitcad-usdz)

  # The IFC reader (mitcad#273) on files written in the tests (no OCCT).
  mitcad_cargo_test(core.ifc mitcad-ifc RELEASE)
  # The compound file container (shared by the .ipt and .rvt readers) and
  # the .rvt/.rfa reader (mitcad#274) on files made in the tests, and on a
  # project and a family of each release (MITCAD_RVT_CORPUS, skipped
  # without it).
  mitcad_cargo_test(core.cfb mitcad-cfb)
  mitcad_cargo_test(core.rvt mitcad-rvt RELEASE)
  # The .solidcraft reader (mitcad#450): formats, upgrades, the container
  # (no OCCT).
  mitcad_cargo_test(core.solidcraft mitcad-solidcraft)
  # The .dwg reader (mitcad#453) on drawings written by its tests in every
  # version (no OCCT).
  mitcad_cargo_test(core.dwg mitcad-dwg)
  # The .3dm reader on its sample model (no OCCT): the chunks, settings,
  # layers, blocks, the geometry classes and their conversion; its corpus
  # test reads MITCAD_3DM_CORPUS and skips without it.
  mitcad_cargo_test(core.3dm mitcad-3dm)
  # The glTF reader (mitcad#1826; no OCCT): binary and JSON files, their
  # buffers and images embedded or beside them, cut short and damaged, and
  # the public-domain sample of core/gltf/samples.
  mitcad_cargo_test(core.gltf mitcad-gltf)
  # The vector helpers on [f64; 3] that the model, the solver and the
  # readers share (mitcad#582; no OCCT).
  mitcad_cargo_test(core.vec3 mitcad-vec3)
  # Form: control cages, their edits, Catmull-Clark subdivision and the
  # limit surface's patches (mitcad#1757; no OCCT).
  mitcad_cargo_test(core.subdiv mitcad-subdiv)
  # Trace Image: image files decoded, edges, outlines, middle lines, the
  # live wire and corridors on synthetic images (mitcad#2674; no OCCT).
  mitcad_cargo_test(core.image-trace mitcad-image-trace)
  # The test runner's scheduling, profiles and parsers (tools/testrun,
  # mitcad#790); its `runs` tests run the runner on a build tree of their
  # own through this build's ctest and cmake (mitcad#2614).
  mitcad_cargo_test(tools.testrun mitcad-testrun
    READS core/cargo-tests.cmake cmake/TestTimeScale.cmake cmake/MacTestScheduling.cmake cmake/MacUiTests.cmake
          tools/test-macos.sh tools/test-macos-test-resources.py)
  set_property(TEST tools.testrun APPEND PROPERTY ENVIRONMENT
               "MITCAD_TESTRUN_CTEST=${CMAKE_CTEST_COMMAND}" "MITCAD_TESTRUN_CMAKE=${CMAKE_COMMAND}")
  # Its time scale test configures a project of its own with this build's
  # generator (mitcad#2683).
  set_property(TEST tools.testrun APPEND PROPERTY ENVIRONMENT
               "MITCAD_TESTRUN_GENERATOR=${CMAKE_GENERATOR}" "MITCAD_TESTRUN_MAKE=${CMAKE_MAKE_PROGRAM}")
  # model_render's camera, software rasterizer and PNG writer (mitcad#1486;
  # no OCCT).
  mitcad_cargo_test(core.preview mitcad-preview)
  # The file managers' thumbnailer of designs (mitcad#1539; no OCCT, no
  # Qt): the preview of a design saved with one, at the sizes asked for.
  mitcad_cargo_test(core.thumbnailer mitcad-thumbnailer)
  # CAM: the 2.5-axis operations' toolpaths, the machine check and the
  # post-processors' golden G-code (mitcad#1013; no OCCT).
  mitcad_cargo_test(core.cam mitcad-cam)
  # CAM setups, operations and machines in the design, its file and the
  # api, on the mock kernel (mitcad#1013, core/model-tests/cam).
  mitcad_cargo_test(core.model.cam mitcad-model-tests-cam)
  # The posts' G-code run through the controllers' own code
  # (core/cam/tests/sim/controller_sim.rs, ignored in core.cam): grbl 1.1's
  # parser and planner on the host (MITCAD_GRBL_SIM) and grblHAL's
  # simulator (MITCAD_GRBLHAL_SIM), both GPL programs run apart, never
  # linked; skipped without the variable (docs/cam.md, "Simulation and
  # checks"). The LinuxCNC turning post's programs through LinuxCNC's
  # stand-alone interpreter (MITCAD_LINUXCNC_SIM, mitcad#2425,
  # core/cam/tests/sim/linuxcnc_lathe_sim.rs), the same way. grblhal_long
  # runs grblHAL's long programs, twice a day (tools/test-categories.tsv,
  # mitcad#6058).
  foreach(sim grbl grblhal linuxcnc grblhal_long)
    add_test(NAME core.cam_${sim}_sim
      COMMAND "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-debug.tsv"
              "-DTEST_NAME=core.cam_${sim}_sim"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake" -- run mitcad-cam ${sim}_sim:: --ignored
              --nocapture --test-threads=1)
    set_tests_properties(core.cam_${sim}_sim PROPERTIES FIXTURES_REQUIRED cargo_tests_debug
      SKIP_REGULAR_EXPRESSION "the controller simulator: skipped" TIMEOUT 1200)
  endforeach()
  # The .serp reader (mitcad#1870; no OCCT): files of its test writer in
  # both forms and every version, a newer one, meshes, layers, colours and
  # blocks, damaged and cut-short files.
  mitcad_cargo_test(core.serp mitcad-serp)
  # MitCad Cloud projects (mitcad#1957; no OCCT): the client against the
  # in-process stand-in for the service, on 127.0.0.1.
  # Its settings catalogue is held against every source of the application.
  mitcad_cargo_test(core.cloud mitcad-cloud READS app)
  # The time scale of a slower machine for the tests that check their own
  # speed (mitcad#2683; MITCAD_TEST_TIME_SCALE, set and unset).
  mitcad_cargo_test(core.test_time mitcad-test-time)
  # The finite element solver (mitcad#1335; no OCCT, no kernel): tet10
  # meshes built in the tests, a constant-stress patch, a cantilever and a
  # thick tube against beam theory and Lamé, loads against reactions, load
  # cases, the pre-check's messages, the direct and iterative solvers.
  # Topology optimisation's benchmark against the published value and its
  # manufacturing constraints (tests/topology/benchmarks.rs and
  # constraints.rs, mitcad#4810) solve many designs, the benchmark up to
  # hundreds. They are parts of their own with a longer timeout,
  # beside the rest; ctest runs the parts at the same time. The budget of
  # each is 100 s in a bundle check (mitcad#6549, core/fea/README.md).
  mitcad_cargo_test(core.fea mitcad-fea
    PARTS topology_benchmarks benchmarks:: topology_constraints constraints::)
  set_tests_properties(core.fea.topology_benchmarks core.fea.topology_constraints PROPERTIES TIMEOUT 3600)
  # The lightest shape and the lightest print (mitcad#6645; no OCCT, no
  # kernel) against closed solutions, solved as a study solves them: a crate
  # above the model, so that the solver's own tests need none. In parts, as
  # each search analyses some ten to twenty bodies (mitcad#7197): the bracket
  # of two bars with its volume over the closed form's in the output, the
  # pulled bars, the prints, the cantilever, the bent bracket, and the rest.
  mitcad_cargo_test(core.fea.lightest mitcad-model-tests-lightest
    PARTS bracket shapes::a_force_beside_a_wall bars shapes::a_pulled_bar prints prints::
          cantilever shapes::a_cantilevers_body bent shapes::a_bent_brackets_body)
  # What its bodies' meshing took, part by part, in the test's output.
  set_property(TEST core.fea.lightest.bracket APPEND PROPERTY ENVIRONMENT "MITCAD_MESH_STAGES=1")
  # The analysis mesher (mitcad#2630; no OCCT, no kernel): boxes and tubes
  # meshed into valid tet10 with their faces, edges and vertices, surfaces
  # refused in words, Lamé's tube solved on generated
  # meshes, and FieldCraft's linear static verification cases on our solver.
  mitcad_cargo_test(core.tetmesh mitcad-tetmesh
    READS third_party/fieldcraft third_party/fieldcraft/*.md)
  # The test flight of a model aircraft (mitcad#6077; no OCCT, no kernel):
  # the equations against closed solutions, two published aircraft's
  # motions, wings against the lifting line and past stall, a glider that is
  # balanced and one that is not, the clock, scripts, wind and a propeller.
  mitcad_cargo_test(core.flight mitcad-flight)
  # The GPU against the CPU on a real adapter (mitcad#3882): the two
  # crates' GPU comparisons with MITCAD_FEA_REQUIRE_GPU set, so that a
  # machine meant to have an adapter fails when it has none; the variable
  # is found on a Linux machine with a Vulkan driver (mitcad#5694), else
  # the test is skipped plainly (core/fea/gpu-check.cmake). Each
  # comparison's adapter and largest relative difference go into the
  # record fea-gpu-record.md beside, with the verdict (criterion 4 on a
  # hardware adapter, or only a check of the GPU code on an emulated one).
  # here-only: the cluster nodes have no Vulkan driver, so the test runs on
  # the machine of the run, which may have an adapter.
  add_test(NAME core.fea_gpu
    COMMAND "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-debug.tsv"
            "-DRUNNER=${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake"
            "-DRECORD=${CMAKE_CURRENT_BINARY_DIR}/fea-gpu-record.md"
            -DPACKAGE=mitcad-fea,mitcad-tetmesh
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fea/gpu-check.cmake")
  set_tests_properties(core.fea_gpu PROPERTIES FIXTURES_REQUIRED cargo_tests_debug
    SKIP_REGULAR_EXPRESSION "the GPU comparison on a real adapter: skipped" TIMEOUT 1500
    LABELS here-only)
  # The rules of that check without a GPU: when it is skipped, what it
  # requires of a machine and what its verdict counts (mitcad#5694).
  add_test(NAME core.fea_gpu_rules
    COMMAND "${CMAKE_COMMAND}" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fea-gpu-rules"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fea/gpu-check-test.cmake")

  # The .kicad_pcb reader (mitcad#2648; no OCCT): the sample board's
  # outline, holes, footprints, copper and silkscreen, the older format,
  # the 3D models' paths.
  mitcad_cargo_test(core.pcb mitcad-pcb)
  # The mean-line pump calculation (mitcad#6075; no OCCT, no kernel): closed
  # solutions and the affinity laws, ten measured pumps, impellers built from
  # known numbers and read back, each refusal's words.
  mitcad_cargo_test(core.pump mitcad-pump)
  # Flow data of components (mitcad#7193; no OCCT, no kernel): the evaluated
  # block's reader and the reference calculation on the format's ten cases,
  # each against a value worked out by hand or a published one.
  mitcad_cargo_test(core.pipe-flow mitcad-pipe-flow)

  # The XT reader (mitcad#2929; no OCCT): the base schema, embedded schema
  # differences, damaged data, its test bodies converted to the neutral
  # model. The .sldprt/.sldasm reader on files of its writer in both
  # containers; its corpus test reads MITCAD_SLDPRT_CORPUS and skips
  # without it.
  mitcad_cargo_test(core.xt mitcad-xt)
  # The reading time of a part of many exact intersections
  # (core/sldprt/tests/read/reading_time.rs, mitcad#4516, mitcad#4610), a
  # ctest of its own, so that its time stands on its own line in a check's
  # log (mitcad#4693). The rest in core.sldprt.rest.
  mitcad_cargo_test(core.sldprt mitcad-sldprt RELEASE PARTS
    reading_time_3 reading_time::a_third_part_of_many_exact_intersections_reads_in_time)
  # A part not found is ctest's skip, so that a check's record says skipped
  # rather than passed in a second (mitcad#4693).
  set_tests_properties(core.sldprt.reading_time_3 PROPERTIES
    SKIP_REGULAR_EXPRESSION "reading time: skipped")
  # The whole corpus under MITCAD_SLDPRT_CORPUS (mitcad#2929, mitcad#2930;
  # core/sldprt/tests/read/: corpus.rs, every container and XT body;
  # history_corpus.rs, every part's feature history; mates_corpus.rs,
  # every assembly's mates): ignored tests that core.sldprt leaves out,
  # far longer than its time limit, so only the full check runs them
  # (FULL_ONLY in tools/ctest-fingerprints.py); each skips without the
  # corpus. In twelve shards side by side (MITCAD_SLDPRT_SHARD, every
  # twelfth file each; the mates, 2 s, whole in the first): read in one
  # test, the reader's 30 min and the histories' 23 min one after the
  # other set the length of the release's whole ctest step.
  set(sldprt_read_shards 12)
  foreach(sldprt_read RANGE 1 ${sldprt_read_shards})
    add_test(NAME sldprt.corpus_reads.${sldprt_read}
      COMMAND "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-release.tsv"
              "-DTEST_NAME=sldprt.corpus_reads.${sldprt_read}"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake" -- run mitcad-sldprt corpus --ignored
              --nocapture)
    # Each shard keeps the histories' census in a file of its own in
    # sldprt-corpus-reads/ (mitcad#5774): a check keeps no lines of a
    # passing test.
    set_tests_properties(sldprt.corpus_reads.${sldprt_read} PROPERTIES FIXTURES_REQUIRED cargo_tests_release
      ENVIRONMENT "MITCAD_SLDPRT_SHARD=${sldprt_read}/${sldprt_read_shards};MITCAD_SLDPRT_CENSUS_DIR=${CMAKE_CURRENT_BINARY_DIR}/sldprt-corpus-reads"
      SKIP_REGULAR_EXPRESSION "MITCAD_SLDPRT_CORPUS not set" TIMEOUT 1800)
  endforeach()
  # The .sldasm import's mates as joints (mitcad#2930) without a kernel:
  # their constraints, the joints their free motions make, the frames and
  # the sides found by their names; moved from the bridges' crate, which
  # has no test binary (mitcad#4444).
  mitcad_cargo_test(core.import-sldprt mitcad-import-sldprt)
  # The .par, .psm and .asm reader (mitcad#6766; no OCCT) on documents of
  # its writer: bodies with their names and colours, a flat pattern, a base
  # and its changes, damaged and unknown files, an assembly's references.
  mitcad_cargo_test(core.par mitcad-par)
  # The steps and the stop of a long read (mitcad#6090; no OCCT): the count,
  # the end of a stopped read and of its threads.
  mitcad_cargo_test(core.reading mitcad-reading)
  # The plain 2D geometry below the sketch (mitcad#4730; no OCCT): curves,
  # intersections, conics, Extend to Meet's meeting points, offsets and
  # corner fillets, with the unit tests that moved with them.
  mitcad_cargo_test(core.geom2d mitcad-geom2d)
  # 2D drafting (mitcad#4729; pure 2D, no OCCT): the entity store with its
  # chunks, tokens, spatial index and queries (a million entities among
  # them), the entities, tables and the chunked saved form.
  mitcad_cargo_test(core.drafting mitcad-drafting)
  # The tests of the .dwg reader and of 2D drafting that read real drawings
  # and plot style tables: ignored tests, which core.dwg and core.drafting
  # leave out, one ctest per folder's variable and crate, so that each shows
  # as skipped when its variable is unset (docs/development.md ".dwg corpus").
  function(mitcad_sample_test name package skipped)
    add_test(NAME ${name}
      COMMAND "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-debug.tsv" "-DTEST_NAME=${name}"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake" -- run ${package} ${ARGN} --ignored --nocapture)
    set_tests_properties(${name} PROPERTIES FIXTURES_REQUIRED cargo_tests_debug SKIP_REGULAR_EXPRESSION "${skipped}")
  endfunction()
  mitcad_sample_test(core.dwg-samples mitcad-dwg "MITCAD_DWG_SAMPLES is not set" the_sample)
  mitcad_sample_test(core.drafting-samples mitcad-drafting "MITCAD_DWG_SAMPLES is not set" the_sample_drawings)
  mitcad_sample_test(core.drafting-dwg2d mitcad-drafting "MITCAD_DWG2D_CORPUS is not set" the_dwg_2d_corpus_reads)
  mitcad_sample_test(core.drafting-dxf2d mitcad-drafting "MITCAD_DXF2D_CORPUS is not set"
    the_dxf_2d_corpus the_corpus_)
  mitcad_sample_test(core.drafting-2d-versions mitcad-drafting
    "MITCAD_DXF2D_CORPUS and MITCAD_DWG2D_CORPUS are not set" the_2d_corpora_are_written_in_every_version)
  # Plot style tables come with an installed program and are not among the
  # test files: only a machine that has them has the test.
  if(DEFINED ENV{MITCAD_PLOT_STYLES})
    mitcad_sample_test(core.drafting-plot-styles mitcad-drafting "MITCAD_PLOT_STYLES is not set"
      the_plot_style_tables_corpus_reads)
  endif()
  # A trial package's identity file (mitcad#5973; no OCCT): each field
  # checked, a bad file refused as a whole, the version and the stored name
  # it gives the process.
  mitcad_cargo_test(core.appinfo mitcad-appinfo)
  # The parts the solvers share (mitcad#6076; no OCCT): the GPU as they open
  # it, and grids of cells over triangle surfaces.
  mitcad_cargo_test(core.gpu mitcad-gpu)
  mitcad_cargo_test(core.voxel mitcad-voxel)
  # Airfoil sections and propellers (mitcad#6074; no OCCT, no kernel):
  # outlines cut from triangles, section data against NACA reports 586 and
  # 661, thrust and torque against a second formulation and measured rotors, blades read back off modelled ones. The measured
  # propellers need MITCAD_PROPELLER_DATA.
  mitcad_cargo_test(core.airfoil mitcad-airfoil)
  mitcad_cargo_test(core.propeller mitcad-propeller)
  # The estimate of fans against measured ones (mitcad#8138): the rotors in
  # ducts of mitcad-propeller and the radial wheels of mitcad-pump.
  add_test(NAME core.fan
    COMMAND "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-debug.tsv"
            "-DRUNNER=${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake"
            -DPACKAGE=mitcad-propeller,mitcad-pump
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fan-tests.cmake")
  set_tests_properties(core.fan PROPERTIES FIXTURES_REQUIRED cargo_tests_debug TIMEOUT 100)
  # The evaluated wing (mitcad#7196; no kernel): panels against their exact
  # sections, wingtips, ribs' outlines inside the skin, spars and openings.
  mitcad_cargo_test(core.wing mitcad-wing)
  # The airflow solver (mitcad#6076; no OCCT, no kernel): exact flows, a
  # warm cavity, the rod in a channel and the sphere against their
  # published values. The long benchmarks need MITCAD_FLOW_BENCHMARKS.
  mitcad_cargo_test(core.flow mitcad-flow)
  if(APPLE)
    # The long sphere check can hit the test timeout under parallel load.
    set_tests_properties(core.flow PROPERTIES RUN_SERIAL TRUE)
  endif()
  # Its GPU steps against the CPU's on a real adapter, as core.fea_gpu.
  add_test(NAME core.flow_gpu
    COMMAND "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-debug.tsv"
            "-DRUNNER=${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake"
            "-DTEST_NAME=core.flow_gpu" -DPACKAGE=mitcad-flow -DFILTER=gpu_backend::
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fea/gpu-check.cmake")
  set_tests_properties(core.flow_gpu PROPERTIES FIXTURES_REQUIRED cargo_tests_debug
    SKIP_REGULAR_EXPRESSION "the GPU comparison on a real adapter: skipped" TIMEOUT 600
    LABELS here-only)
  # The acoustics of a loudspeaker (mitcad#7998; no OCCT, no kernel): boxes
  # against the papers' formulas, the air in a box against its exact standing
  # waves, a panel on a box of air, the pulsating sphere and a piston in a
  # sphere against their series, filters against theirs, the files' variants.
  # The long cases need MITCAD_ACOUSTICS_LONG (core/acoustics/README.md).
  mitcad_cargo_test(core.acoustics mitcad-acoustics)
  # Its products on the GPU against the CPU's on a real adapter, as
  # core.fea_gpu.
  add_test(NAME core.acoustics_gpu
    COMMAND "${CMAKE_COMMAND}" "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-debug.tsv"
            "-DRUNNER=${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake"
            "-DTEST_NAME=core.acoustics_gpu" -DPACKAGE=mitcad-acoustics -DFILTER=gpu_backend::
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fea/gpu-check.cmake")
  set_tests_properties(core.acoustics_gpu PROPERTIES FIXTURES_REQUIRED cargo_tests_debug
    SKIP_REGULAR_EXPRESSION "the GPU comparison on a real adapter: skipped" TIMEOUT 600
    LABELS here-only)
  # Aerodynamics of a model aircraft (mitcad#6073; no OCCT, no kernel): the
  # vortex lattice against closed solutions and a textbook's wing, coupled
  # to section data against measured wings (SERI/STR-217-2559, NACA TN
  # 1270), balance, stability, stall and refusals of a glider, its surfaces
  # read off triangles.
  mitcad_cargo_test(core.aero mitcad-aero)

  # The fixtures that build the test binaries, and the documentation tests
  # (cargo with the fixture's packages, so that it builds nothing again).
  foreach(profile debug release)
    get_property(packages GLOBAL PROPERTY MITCAD_CARGO_TESTS_${profile})
    if(NOT packages)
      continue()
    endif()
    set(suffix "")
    set(release "")
    if(profile STREQUAL "release")
      set(suffix _release)
      set(release --release)
    endif()
    # Incremental compilation is part of the hash in the names of the files
    # cargo builds for Mitcad's crates: a CARGO_INCREMENTAL inherited from
    # the shell (0 for one run, unset for the next) built every crate and
    # test binary again beside the earlier ones (mitcad#796). The test
    # builds pin it to the profile's default (on in debug, off in release),
    # off in debug too with MITCAD_CARGO_TEST_INCREMENTAL=OFF, and leave it
    # to the compiler cache's environment, which turns it off.
    set(incremental 0)
    if(profile STREQUAL "debug" AND MITCAD_CARGO_TEST_INCREMENTAL)
      set(incremental 1)
    endif()
    set(cargo_build_environment "CARGO_TARGET_DIR=${cargo_target_${profile}}" ${cargo_test_environment})
    if(NOT MITCAD_RUST_CACHE_ENVIRONMENT MATCHES "CARGO_INCREMENTAL=")
      list(APPEND cargo_build_environment "CARGO_INCREMENTAL=${incremental}")
    endif()
    list(APPEND cargo_build_environment ${MITCAD_RUST_CACHE_ENVIRONMENT})
    # Linux: the crates' examples and programs that the test build
    # (cargo-tests.cmake) builds here are on the dev profile, not the test
    # profile, so the top-level "unpacked" split (CMakeLists.txt) still made each incremental
    # session hard-link their .dwo files into examples/ under a new name,
    # hundreds to over a thousand a day in a check folder (mitcad#4907, after
    # mitcad#4765 turned the split off for the test profile). This folder
    # (core/cargo-test) builds the dev profile without the split; the
    # library build (Corrosion) keeps "unpacked". The doctests share the
    # folder and get the same setting, so they reuse the build's units.
    # Windows (rustc accepts only "packed") and macOS are unchanged.
    if(UNIX AND NOT APPLE)
      list(FILTER cargo_build_environment EXCLUDE REGEX "^CARGO_PROFILE_DEV_SPLIT_DEBUGINFO=")
      list(APPEND cargo_build_environment "CARGO_PROFILE_DEV_SPLIT_DEBUGINFO=off")
    endif()
    add_test(NAME core.cargo_build${suffix}
      COMMAND "${CMAKE_COMMAND}" "-DCARGO=${Rust_CARGO_CACHED}" "-DMANIFEST=${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml"
              "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-${profile}.tsv"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake" -- build ${release} ${packages})
    # A build from scratch (a new build folder, a new toolchain) takes long
    # in a VM. Unsupported platforms run it alone (RUN_SERIAL): a debug
    # build from scratch beside the release profile's crate tests, geometry and the
    # .rvt corpus ran the Linux release check of 0.10.0 out of its memory
    # limit (18.10.2026).
    # On Linux the test runner (mitcad-testrun, mitcad#790) schedules by a
    # memory budget and each test's measured peak, and the build uses only
    # check-all's 8 cargo jobs of the machine's cores, so there the build
    # runs beside the tests that do not need it (C++, geometry, CLI, UI),
    # one cargo build at a time (RESOURCE_LOCK), instead of alone for its
    # ten minutes. Windows likewise: its cargo jobs follow the available
    # memory (cargo-tests.cmake, mitcad#796) and its merge checks and
    # release run the tests through the test runner. macOS now samples
    # process-tree RSS, reserves compiler headroom and caps compiler jobs.
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux" OR WIN32 OR APPLE)
      set(cargo_build_alone RESOURCE_LOCK cargo_build)
    else()
      set(cargo_build_alone RUN_SERIAL TRUE)
    endif()
    # 7200 s, not 3600 (2.12.2026, check pipeline plan R3): on a machine with a compile gate each rustc
    # first waits for its memory at the compile gate (check-all.sh,
    # MITCAD_COMPILE_GATE), and that wait is inside this test's time.
    set_tests_properties(core.cargo_build${suffix} PROPERTIES FIXTURES_SETUP cargo_tests_${profile}
      ENVIRONMENT "${cargo_build_environment}" TIMEOUT 7200 ${cargo_build_alone})
    include("${CMAKE_SOURCE_DIR}/cmake/MacTestScheduling.cmake")
    mitcad_macos_cargo_build(core.cargo_build${suffix})
    # Through cargo-tests.cmake (2.12.2026, check pipeline plan D3), under
    # the build's lock of its folder; a scoped check skips them
    # (MITCAD_DOCTEST_PACKAGES=none, mitcad#3884), --full runs every crate's.
    # 7200 s like core.cargo_build, not ctest's default 1500 (mitcad#3149):
    # the doctests compile too, each rustc and rustdoc first waiting for its
    # memory at the compile gate (check-all.sh, MITCAD_COMPILE_GATE) while
    # the check's own build runs beside them, and those waits are inside
    # this test's time. The other rows of cargo-tests.cmake ("run",
    # "parts") only run the binaries the fixture built and compile nothing.
    add_test(NAME core.doctests${suffix}
      COMMAND "${CMAKE_COMMAND}" "-DCARGO=${Rust_CARGO_CACHED}" "-DMANIFEST=${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml"
              "-DLIST=${CMAKE_CURRENT_BINARY_DIR}/cargo-test/tests-${profile}.tsv"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/cargo-tests.cmake" -- doc ${release} ${packages})
    set_tests_properties(core.doctests${suffix} PROPERTIES FIXTURES_REQUIRED cargo_tests_${profile}
      ENVIRONMENT "${cargo_build_environment}" RESOURCE_LOCK cargo_build TIMEOUT 7200)
  endforeach()
endif()
