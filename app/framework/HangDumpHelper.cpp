// SPDX-License-Identifier: MIT
#include "HangDumpHelper.hpp"

#ifdef _WIN32

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <cstddef>
#include <string>
#include <vector>

#include <QByteArray>
#include <QDir>
#include <QFileInfo>

#include "../update/RunningPrograms.hpp"

namespace mitcad {
namespace {

// More than a path or an answer takes: neither side waits for the other.
constexpr DWORD kPipeBytes = 65536;

QString failedCall(const char* call, DWORD error) {
  return QStringLiteral("%1 failed (error %2)").arg(QLatin1String(call)).arg(static_cast<qulonglong>(error));
}

void closeHandle(void*& handle) {
  if (handle != nullptr) {
    CloseHandle(handle);
    handle = nullptr;
  }
}

} // namespace

std::unique_ptr<HangDumpHelper> HangDumpHelper::start(const QString& program, QString& problem) {
  if (program.isEmpty() || !QFileInfo(program).isFile()) {
    problem = QStringLiteral("mitcad-cli.exe is not beside MitCad");
    return nullptr;
  }
  std::unique_ptr<HangDumpHelper> helper(new HangDumpHelper);
  helper->m_job = CreateJobObjectW(nullptr, nullptr);
  if (helper->m_job == nullptr) {
    problem = failedCall("CreateJobObject", GetLastError());
    return nullptr;
  }
  JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits{};
  limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
  if (!SetInformationJobObject(helper->m_job, JobObjectExtendedLimitInformation, &limits, sizeof(limits))) {
    problem = failedCall("SetInformationJobObject", GetLastError());
    return nullptr;
  }

  // The helper's ends of the pipes, closed here once it has them; only they
  // are inherited, and only by the helper.
  void* input = nullptr;
  void* output = nullptr;
  if (!CreatePipe(&input, &helper->m_request, nullptr, kPipeBytes) ||
      !CreatePipe(&helper->m_answer, &output, nullptr, kPipeBytes) ||
      !SetHandleInformation(input, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) ||
      !SetHandleInformation(output, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT)) {
    problem = failedCall("CreatePipe", GetLastError());
    closeHandle(input);
    closeHandle(output);
    return nullptr;
  }
  SIZE_T size = 0;
  InitializeProcThreadAttributeList(nullptr, 1, 0, &size);
  std::vector<unsigned char> storage(size);
  auto* attributes = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(storage.data());
  if (!InitializeProcThreadAttributeList(attributes, 1, 0, &size)) {
    problem = failedCall("InitializeProcThreadAttributeList", GetLastError());
    closeHandle(input);
    closeHandle(output);
    return nullptr;
  }
  HANDLE inherited[] = {input, output};
  STARTUPINFOEXW startup{};
  startup.StartupInfo.cb = static_cast<DWORD>(sizeof(startup));
  startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
  startup.StartupInfo.hStdInput = input;
  startup.StartupInfo.hStdOutput = output;
  startup.StartupInfo.hStdError = output;
  startup.lpAttributeList = attributes;
  const std::wstring path = QDir::toNativeSeparators(program).toStdWString();
  std::wstring command = L"\"" + path + L"\" " + QStringLiteral(MITCAD_HANG_DUMP_COMMAND).toStdWString() + L" " +
                         std::to_wstring(GetCurrentProcessId());
  PROCESS_INFORMATION made{};
  DWORD error = 0;
  if (!UpdateProcThreadAttribute(attributes, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, inherited, sizeof(inherited),
                                 nullptr, nullptr) ||
      !CreateProcessW(path.c_str(), command.data(), nullptr, nullptr, TRUE,
                      CREATE_SUSPENDED | CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT, nullptr, nullptr,
                      &startup.StartupInfo, &made)) {
    error = GetLastError();
    problem = failedCall("CreateProcess", error);
  }
  DeleteProcThreadAttributeList(attributes);
  closeHandle(input);
  closeHandle(output);
  if (made.hProcess == nullptr) {
    return nullptr;
  }
  helper->m_process = made.hProcess;
  helper->m_thread = made.hThread;
  helper->m_processId = made.dwProcessId;
  // Outside the job it would stay behind, suspended, when MitCad is ended.
  if (!AssignProcessToJobObject(helper->m_job, made.hProcess)) {
    problem = failedCall("AssignProcessToJobObject", GetLastError());
    return nullptr;
  }
  helper->m_marker =
      CreateEventW(nullptr, TRUE, FALSE, installation::hangDumpEventName(made.dwProcessId).c_str());
  return helper;
}

HangDumpHelper::~HangDumpHelper() {
  if (m_process != nullptr && WaitForSingleObject(m_process, 0) == WAIT_TIMEOUT) {
    TerminateProcess(m_process, 1);
    // Gone before MitCad is: an update that waits for MitCad's end then
    // finds none of its files in use.
    WaitForSingleObject(m_process, 1000);
  }
  for (void** handle : {&m_thread, &m_process, &m_request, &m_answer, &m_marker, &m_job}) {
    closeHandle(*handle);
  }
}

bool HangDumpHelper::write(const QString& path, QString& problem) {
  QByteArray line = path.toUtf8();
  line.append('\n');
  DWORD done = 0;
  if (!WriteFile(m_request, line.constData(), static_cast<DWORD>(line.size()), &done, nullptr) ||
      done != static_cast<DWORD>(line.size())) {
    problem = failedCall("WriteFile", GetLastError());
    return false;
  }
  if (ResumeThread(m_thread) == static_cast<DWORD>(-1)) {
    problem = failedCall("ResumeThread", GetLastError());
    return false;
  }
  WaitForSingleObject(m_process, INFINITE);
  DWORD code = 1;
  GetExitCodeProcess(m_process, &code);
  if (code == 0) {
    return true;
  }
  DWORD waiting = 0;
  QByteArray answer;
  if (PeekNamedPipe(m_answer, nullptr, 0, nullptr, &waiting, nullptr) && waiting > 0) {
    answer.resize(static_cast<qsizetype>(waiting));
    DWORD read = 0;
    if (!ReadFile(m_answer, answer.data(), waiting, &read, nullptr)) {
      read = 0;
    }
    answer.resize(static_cast<qsizetype>(read));
  }
  problem = QString::fromUtf8(answer).simplified();
  if (problem.isEmpty()) {
    // Ended by the system before its first line (a DLL not found, say).
    problem = QStringLiteral("it ended with the exit code 0x%1")
                  .arg(static_cast<qulonglong>(code), 8, 16, QLatin1Char('0'));
  }
  return false;
}

} // namespace mitcad

#endif
