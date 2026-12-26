// SPDX-License-Identifier: MIT
#include "TestLoaderLock.hpp"

#include <QtGlobal>

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace mitcad {

bool sleepHoldingLoaderLock(int milliseconds) {
#ifdef _WIN32
  // ntdll's own calls, in no header: the lock's flags (0: wait for it), how
  // it was taken, and the cookie that gives it back.
  using LockCall = LONG(NTAPI*)(ULONG, ULONG*, ULONG_PTR*);
  using UnlockCall = LONG(NTAPI*)(ULONG, ULONG_PTR);
  const HMODULE ntdll = GetModuleHandleW(L"ntdll.dll");
  if (ntdll == nullptr) {
    return false;
  }
  const auto take = reinterpret_cast<LockCall>(reinterpret_cast<void*>(GetProcAddress(ntdll, "LdrLockLoaderLock")));
  const auto give =
      reinterpret_cast<UnlockCall>(reinterpret_cast<void*>(GetProcAddress(ntdll, "LdrUnlockLoaderLock")));
  ULONG taken = 0;
  ULONG_PTR cookie = 0;
  if (take == nullptr || give == nullptr || take(0, &taken, &cookie) < 0) {
    return false;
  }
  Sleep(static_cast<DWORD>(milliseconds));
  give(0, cookie);
  return true;
#else
  Q_UNUSED(milliseconds);
  return false;
#endif
}

} // namespace mitcad
