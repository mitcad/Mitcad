// SPDX-License-Identifier: MIT
// Whether CEF's helper processes run sandboxed (mitcad#2679): see
// BrowserSandbox.hpp.
#include "BrowserSandbox.hpp"

#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QtGlobal>

#if defined(__linux__)
#include <cerrno>
#include <cstddef>
#include <cstdio>

#include <fcntl.h>
#include <sched.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>
#endif

namespace mitcad::browsersandbox {

using tutorialrules::BrowserSandbox;

QString setuidHelperPath(const QString& executableFolder, bool helperBesideExecutable, bool executableOwnedByUser,
                         const QString& develSandbox) {
  if (helperBesideExecutable) {
    return QDir(executableFolder).filePath(QStringLiteral("chrome-sandbox"));
  }
  if (executableOwnedByUser && !develSandbox.isEmpty()) {
    return develSandbox;
  }
  return QString();
}

bool setuidHelperUsable(const SetuidHelper& helper) {
  return !helper.path.isEmpty() && helper.exists && helper.rootOwned && helper.setuid && helper.othersExecute;
}

SandboxChoice chooseLinuxSandbox(bool userNamespaces, const SetuidHelper& helper, bool helperBesideExecutable) {
  SandboxChoice choice;
  if (userNamespaces) {
    choice.state = BrowserSandbox::On;
    choice.how = QStringLiteral("user namespaces");
    return choice;
  }
  if (setuidHelperUsable(helper)) {
    choice.state = BrowserSandbox::On;
    // Chromium finds one beside the executable by itself, one elsewhere
    // through CHROME_DEVEL_SANDBOX (set, as it was found so).
    choice.how = QStringLiteral("the setuid helper %1%2")
                     .arg(QDir::toNativeSeparators(helper.path),
                          helperBesideExecutable ? QString() : QStringLiteral(", CHROME_DEVEL_SANDBOX"));
    return choice;
  }
  choice.state = BrowserSandbox::Unavailable;
  if (helper.path.isEmpty()) {
    choice.how = QStringLiteral("the system allows no user namespaces and there is no setuid helper");
  } else if (!helper.exists) {
    choice.how = QStringLiteral("the system allows no user namespaces and the setuid helper %1 is missing")
                     .arg(QDir::toNativeSeparators(helper.path));
  } else {
    choice.how = QStringLiteral("the system allows no user namespaces and the setuid helper %1 is not root's "
                                "with its setuid bit and executable by everyone")
                     .arg(QDir::toNativeSeparators(helper.path));
  }
  return choice;
}

SandboxChoice chooseMacSandbox(bool helpersSandboxed) {
  SandboxChoice choice;
  if (helpersSandboxed) {
    choice.state = BrowserSandbox::On;
    choice.how = QStringLiteral("the helper apps sandbox themselves before CEF loads");
  } else {
    choice.state = BrowserSandbox::Unsupported;
    choice.how = QStringLiteral("the helper apps are built without it");
  }
  return choice;
}

QString sandboxWords(const SandboxChoice& choice) {
  return QStringLiteral("%1 (%2)").arg(choice.state == BrowserSandbox::On ? QStringLiteral("on") : QStringLiteral("off"),
                                       choice.how);
}

namespace {

#if defined(__linux__)

// One write of `size` bytes to an existing file; async-signal-safe (the
// probe's child of a process with threads).
bool writeFile(const char* path, const char* text, std::size_t size) {
  const int fd = ::open(path, O_WRONLY | O_CLOEXEC);
  if (fd < 0) {
    return false;
  }
  const ssize_t written = ::write(fd, text, size);
  ::close(fd);
  return written == static_cast<ssize_t>(size);
}

// Whether this process may make the namespaces Chromium's sandbox puts its
// helpers in: a child (single-threaded after fork, so that unshare of a
// user namespace is allowed) makes a user namespace, maps its own uid and
// gid into it (a system that restricts unprivileged user namespaces, as
// AppArmor's restriction does, refuses this), then new PID and network
// namespaces in it. Only async-signal-safe calls in the child.
bool userNamespacesUsable() {
  char uidMap[64];
  char gidMap[64];
  const int uidLength = std::snprintf(uidMap, sizeof uidMap, "%u %u 1\n", static_cast<unsigned>(::getuid()),
                                      static_cast<unsigned>(::getuid()));
  const int gidLength = std::snprintf(gidMap, sizeof gidMap, "%u %u 1\n", static_cast<unsigned>(::getgid()),
                                      static_cast<unsigned>(::getgid()));
  if (uidLength <= 0 || gidLength <= 0 || uidLength >= static_cast<int>(sizeof uidMap) ||
      gidLength >= static_cast<int>(sizeof gidMap)) {
    return false;
  }
  const pid_t child = ::fork();
  if (child < 0) {
    return false;
  }
  if (child == 0) {
    if (::unshare(CLONE_NEWUSER) != 0) {
      ::_exit(1);
    }
    // Not there on old kernels; gid_map is then written without it.
    writeFile("/proc/self/setgroups", "deny", 4);
    if (!writeFile("/proc/self/uid_map", uidMap, static_cast<std::size_t>(uidLength)) ||
        !writeFile("/proc/self/gid_map", gidMap, static_cast<std::size_t>(gidLength))) {
      ::_exit(2);
    }
    if (::unshare(CLONE_NEWPID | CLONE_NEWNET) != 0) {
      ::_exit(3);
    }
    ::_exit(0);
  }
  int status = 0;
  while (::waitpid(child, &status, 0) < 0) {
    if (errno != EINTR) {
      return false;
    }
  }
  return WIFEXITED(status) && WEXITSTATUS(status) == 0;
}

SetuidHelper statHelper(const QString& path) {
  SetuidHelper helper;
  helper.path = path;
  if (path.isEmpty()) {
    return helper;
  }
  struct stat info {};
  const QByteArray native = QFile::encodeName(path);
  if (::stat(native.constData(), &info) != 0 || !S_ISREG(info.st_mode)) {
    return helper;
  }
  helper.exists = true;
  helper.rootOwned = info.st_uid == 0;
  helper.setuid = (info.st_mode & S_ISUID) != 0;
  helper.othersExecute = (info.st_mode & S_IXOTH) != 0;
  return helper;
}

SandboxChoice decideLinux() {
  const QString folder = QCoreApplication::applicationDirPath();
  const bool beside = QFileInfo::exists(QDir(folder).filePath(QStringLiteral("chrome-sandbox")));
  struct stat self {};
  const bool ownExecutable = ::stat("/proc/self/exe", &self) == 0 && self.st_uid == ::getuid();
  const SetuidHelper helper =
      statHelper(setuidHelperPath(folder, beside, ownExecutable, qEnvironmentVariable("CHROME_DEVEL_SANDBOX")));
  return chooseLinuxSandbox(userNamespacesUsable(), helper, beside);
}

#endif

SandboxChoice decide() {
#if defined(__linux__)
  return decideLinux();
#elif defined(__APPLE__)
#if defined(MITCAD_BROWSER_SANDBOXED_HELPERS)
  return chooseMacSandbox(true);
#else
  return chooseMacSandbox(false);
#endif
#else
  SandboxChoice choice;
  choice.state = BrowserSandbox::Unsupported;
  choice.how = QStringLiteral("not built for this platform yet");
  return choice;
#endif
}

} // namespace

const SandboxChoice& sandboxChoice() {
  static const SandboxChoice choice = decide();
  return choice;
}

} // namespace mitcad::browsersandbox
