<!-- SPDX-License-Identifier: MIT -->
# How a process of MitCad's ends on Windows, and what is left (mitcad#7060)

The application, the import worker and the render worker install the same
handlers (`crash::install`, `app/report/CrashHandler.cpp`). Some ends call
none of them. What each end leaves in the crash folder and the log folder:

| End | Who writes | Signal of the report |
|---|---|---|
| An unhandled exception, a stack overflow | the process, from its exception filter | `EXCEPTION_…`, `CXX_EXCEPTION` |
| `abort()`, `std::terminate` | the process, from its SIGABRT handler | `SIGABRT` |
| An invalid argument in a call of the C runtime | the process, from `_set_invalid_parameter_handler` | `INVALID_CRT_PARAMETER` |
| A pure virtual call | the process, from `_set_purecall_handler` | `FATAL_APP_EXIT` |
| `__fastfail`: a `/GS` failure, Rust's abort | the crash module, from outside | `FAST_FAIL`, the code in `message` |
| A corrupt heap that the heap finds | the crash module, from outside | `HEAP_CORRUPTION` |
| A fault while the crashed thread holds the heap's lock | the crash module, from outside | `EXCEPTION_…`, `CXX_EXCEPTION` |
| `TerminateProcess`, the task manager | nobody | none |

Each end that is written leaves one `crash-<time>-<pid>.crash` and one
`crash-<time>-<pid>.dmp`, and is offered like any crash.

**The crash module** `mitcad-crash.dll` (`app/report/CrashModule.cpp`) lies
beside the programs. Windows Error Reporting loads it into its own process,
`WerFault.exe`, while the crashed process stands still, so it needs neither
that process's heap nor its locks. It reads the report's facts (the header,
the last actions, the folders) from the crashed process's memory through
`CrashMemory` (`app/report/CrashMemory.hpp`), whose address the process gave
with `WerRegisterRuntimeExceptionModule`.

- Windows loads a module only when a value named by its path is under
  `Software\Microsoft\Windows\Windows Error Reporting\RuntimeExceptionHelperModules`
  in `HKEY_CURRENT_USER` or `HKEY_LOCAL_MACHINE`. Each start writes the
  user's; the installer writes and removes its scope's.
- It claims no crash, so Windows keeps its own record of it as before.
- It writes only what the process has not written: `abort()` ends in a
  fail-fast exit too, after the SIGABRT handler has written both files.
- It needs Windows 10 2004, which tells a module whether the process ends
  (`bIsFatal`), and Windows Error Reporting on.
- `LocalDumps`, Windows' own setting for dumps, was not taken: it is read
  from `HKEY_LOCAL_MACHINE` only, which needs an administrator, and it
  leaves no report to offer.

**A corrupt heap** raises an exception that only a vectored handler sees.
The heap's lock may be held then, so the process writes nothing itself: the
handler passes the exception on with `RaiseFailFastException`, which goes to
Windows Error Reporting past every other handler.

The heap does not always find the damage: it can fault on an address it
reads from the damaged block (mitcad#7667). That is an unhandled exception
like any other, but the crashed thread still holds the heap's lock, and no
other thread of the process can write a report. So the exception filter
first lets a thread of its own take the lock. When that thread has not
ended after three seconds, the filter leaves the exception to the crash
module in the same way. It does so too when its own report is not written
after a minute. Without the module the process tries to write the report
itself.

**An end that left no dump** (`app/framework/EndRecord.cpp`): the next start
reads Windows' application log since that session's start, on a thread of its
own, for an *Application Error* (1000) or an *Application Hang* (1002) of the
session's process id. It logs one line:

- `How session-… ended: a crash (exception 0xc0000409 in ucrtbase.dll at
  0x7286e), which Windows recorded at …`
- `How session-… ended: it did not answer and was closed, which Windows
  recorded at …`
- `How session-… ended: nothing is known: Windows recorded neither a crash
  nor a hang of it, as when the task manager or another program ends a
  process`, or `; its log's last line is of …, and Windows started again
  at …`
- `How session-… ended: nothing is known (Windows' application log cannot
  be read: …)`

Windows keeps no exit code of a process that is gone.

**Tests.** `MITCAD_TEST_CRASH=<process>-<end>` (`app`, `import-worker`,
`render-worker`; `fast-fail`, `heap-corruption`, `invalid-parameter`,
`pure-call`, `stack-overflow`, `abort`, `heap-fault`) really ends the
process so; `heap-fault` is a fault under the heap's lock, and
`heap-corruption` leaves either signal of a corrupt heap.
`tools/ui-windows-process-ends-test.ps1` (ctest
`app.ui-windows-process-ends`) makes them all and reads what is left; the
unit test `process_end_reports` reads the texts on every platform.
