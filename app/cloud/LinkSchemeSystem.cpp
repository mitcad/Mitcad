// SPDX-License-Identifier: MIT
// This run's location of the mitcad:// scheme (mitcad#2450, LinkScheme.hpp):
// the system's, or a UI test's (MITCAD_TEST_LINK_SCHEME). Apart from
// LinkScheme.cpp, which the unit tests build, because it reaches macOS's
// system calls (platform/MacChrome.hpp).
#include "LinkScheme.hpp"

#include <QCoreApplication>
#include <QDir>

#include "../platform/MacChrome.hpp"
#include "CloudLinkData.hpp"

namespace mitcad::links {
namespace {

// This MitCad: the application bundle (macOS), the AppImage (Linux, as its
// desktop file runs it), else the program.
QString thisProgram() {
#ifdef Q_OS_MACOS
  // <bundle>.app/Contents/MacOS/mitcad
  const QString bundle = QDir::cleanPath(QDir(QCoreApplication::applicationDirPath()).filePath(QStringLiteral("../..")));
  if (bundle.endsWith(QStringLiteral(".app"))) {
    return bundle;
  }
#elif !defined(Q_OS_WIN)
  const QString appImage = qEnvironmentVariable("APPIMAGE");
  if (!appImage.isEmpty()) {
    return appImage;
  }
#endif
  return QCoreApplication::applicationFilePath();
}

} // namespace

SchemeLocation schemeLocation() {
  if (testSchemeLocationSet()) {
    return testSchemeLocation(qEnvironmentVariable("MITCAD_TEST_LINK_SCHEME"), thisProgram());
  }
  SchemeLocation location;
  location.program = thisProgram();
#if defined(Q_OS_WIN)
  location.userClasses = QStringLiteral("HKEY_CURRENT_USER\\Software\\Classes");
  location.machineClasses = QStringLiteral("HKEY_LOCAL_MACHINE\\Software\\Classes");
#elif defined(Q_OS_MACOS)
  const QString scheme = QString::fromLatin1(kScheme);
  location.handler = [scheme] { return mac::urlSchemeHandler(scheme); };
  location.makeHandler = [scheme](SchemeFailure* failure) {
    switch (mac::setUrlSchemeHandler(scheme, 10000)) {
    case mac::SchemeHandlerResult::Done:
      return true;
    case mac::SchemeHandlerResult::Refused:
      *failure = SchemeFailure::Refused;
      return false;
    case mac::SchemeHandlerResult::NoAnswer:
      *failure = SchemeFailure::NoAnswer;
      return false;
    case mac::SchemeHandlerResult::TooOld:
      *failure = SchemeFailure::TooOld;
      return false;
    }
    *failure = SchemeFailure::Refused;
    return false;
  };
#endif
  return location;
}

} // namespace mitcad::links
