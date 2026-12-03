# SPDX-License-Identifier: MIT
# The Intel Mac build (x86_64, mitcad#2994): vcpkg's x64-osx community
# triplet with dynamic libraries, plus the deployment target, as
# arm64-osx-dynamic.cmake does for Apple Silicon. CMakePresets.json's
# macos-x64 presets set the same 14.4, the minimum of the Qt 6.12 binaries
# (Qt's macOS binaries are universal, so the same Qt serves both builds).
# Dynamic libraries because OCCT is LGPL (docs/development.md, licence policy).
set(VCPKG_TARGET_ARCHITECTURE x64)
set(VCPKG_CRT_LINKAGE dynamic)
set(VCPKG_LIBRARY_LINKAGE dynamic)
set(VCPKG_CMAKE_SYSTEM_NAME Darwin)
set(VCPKG_OSX_ARCHITECTURES x86_64)
set(VCPKG_OSX_DEPLOYMENT_TARGET 14.4)
