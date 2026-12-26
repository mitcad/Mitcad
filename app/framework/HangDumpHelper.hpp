// SPDX-License-Identifier: MIT
#pragma once

// The process that writes a hang's minidump on Windows (mitcad#6553):
// mitcad-cli.exe beside MitCad with the command kHangDumpCommand, which is
// not in its help (tools/cli/hang-dump.cpp). MiniDumpWriteDump on the own
// process may wait for a lock that the hung thread holds (the loader lock,
// under a shell extension or a driver) and then never ends; from another
// process it needs none of MitCad's locks.
//
// The process is made with the hang watchdog, suspended, so that a hang
// only has to wake it: CreateProcess itself may load a library in the
// process that calls it, which takes the loader lock. Until then it has run
// nothing, loaded no library and uses next to no memory. It ends with
// MitCad however MitCad ends (a job object), and the updater and the
// installer do not list it as a program of its own
// (update/RunningPrograms.hpp, hangDumpEventName).
//
// What the two say to each other: the command line has MitCad's process id;
// the dump's path is one UTF-8 line on the helper's standard input; the exit
// code 0 means written, else its standard output says why not.

// The hidden command of mitcad-cli, "write-hang-dump <process id>".
#define MITCAD_HANG_DUMP_COMMAND "write-hang-dump"

#ifdef _WIN32

#include <memory>

#include <QString>

namespace mitcad {

class HangDumpHelper {
public:
  // `program` (mitcad-cli.exe) made ready and suspended; nullptr with the
  // reason in `problem`. Any thread, never in a hang.
  static std::unique_ptr<HangDumpHelper> start(const QString& program, QString& problem);
  // Ends the process when it still waits.
  ~HangDumpHelper();
  HangDumpHelper(const HangDumpHelper&) = delete;
  HangDumpHelper& operator=(const HangDumpHelper&) = delete;

  unsigned long processId() const { return m_processId; }
  // Wakes the process to write the dump of this one to `path` and waits
  // until it has ended, however long that takes: true when written, else
  // why not in `problem`. Once. Takes no lock of the loader's.
  bool write(const QString& path, QString& problem);

private:
  HangDumpHelper() = default;

  // Windows handles, null for none.
  void* m_job = nullptr;      // ends the process with MitCad
  void* m_marker = nullptr;   // the event the updater knows it by
  void* m_process = nullptr;
  void* m_thread = nullptr;   // its main thread, suspended
  void* m_request = nullptr;  // written: its standard input
  void* m_answer = nullptr;   // read: its standard output and error
  unsigned long m_processId = 0;
};

} // namespace mitcad

#endif
