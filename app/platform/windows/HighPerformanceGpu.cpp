// SPDX-License-Identifier: MIT
//
// The high-performance graphics card on Windows computers with two of them
// (mitcad#2743, GitHub mitcad/Mitcad#818). On a laptop with an integrated
// GPU and a dedicated NVIDIA or AMD one, the graphics drivers start a
// process on the integrated GPU unless the user chose otherwise for it or
// its executable exports one of these two variables with the value 1. The
// drivers read them from the executable's export table when they load into
// the process, before the first OpenGL context, so they must be exported by
// mitcad.exe itself (not by a DLL) and hold their value before any code
// runs, which statically initialised data does.
//
// They are a default, not a choice over the user's: the per-app preference
// in Windows' Graphics settings (Power saving or High performance) and the
// driver's own per-program setting still decide when they are set. On a
// computer with one graphics card the drivers ignore the variables.
//
// The ctest app.windows-gpu-preference-exports checks that the built
// executable exports both with the value 1
// (tests/gpu_preference_exports.cpp).

#ifdef _WIN32

extern "C" {
// NVIDIA Optimus: "Enabling High Performance Graphics Rendering on Optimus
// Systems" (a DWORD; 1 requests the dedicated GPU).
__declspec(dllexport) extern unsigned long NvOptimusEnablement;
__declspec(dllexport) unsigned long NvOptimusEnablement = 0x00000001UL;
// AMD PowerXpress / switchable graphics: an int, 1 requests the dedicated
// GPU.
__declspec(dllexport) extern int AmdPowerXpressRequestHighPerformance;
__declspec(dllexport) int AmdPowerXpressRequestHighPerformance = 1;
}

#endif
