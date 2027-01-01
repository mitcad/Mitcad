// SPDX-License-Identifier: MIT
#include "CloudLinkData.hpp"
#include "../mcp/LogNames.hpp"

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QSettings>
#include <QStandardPaths>
#include <QStringDecoder>

namespace mitcad::links {
namespace {

const QString kOpenKey = QStringLiteral("links/openCloud");
const QString kAskKey = QStringLiteral("links/askCloud");

// The context lupdate gives tr() in this namespace, where the catalogue keeps these texts.
QString tr(const char* text) { return QCoreApplication::translate("mitcad::links", text); }

} // namespace

bool isLink(const QString& argument) {
  return argument.startsWith(QLatin1String(kScheme) + QLatin1Char(':'), Qt::CaseInsensitive);
}

QString socketNameFor(const QString& settingsFile, const QString& user, const QString& runtimeDir) {
  const QByteArray key = QCryptographicHash::hash((settingsFile + QLatin1Char('\n') + user).toUtf8(),
                                                  QCryptographicHash::Sha256)
                             .toHex()
                             .left(16);
  const QString name = QStringLiteral("mitcad-links-%1").arg(QString::fromLatin1(key));
#ifdef Q_OS_WIN
  Q_UNUSED(runtimeDir);
  return name;
#else
  // A full path: a folder of the user's own, not the shared temporary one.
  const QString folder = runtimeDir.isEmpty() ? QDir::tempPath() : runtimeDir;
  return QDir(folder).filePath(name);
#endif
}

QString socketName() {
  QString user = qEnvironmentVariable("USER");
  if (user.isEmpty()) {
    user = qEnvironmentVariable("USERNAME");
  }
  return socketNameFor(QSettings().fileName(), user,
                       QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation));
}

QString startSocketName() {
  QString name = socketName();
  // The key is the name's end, a folder may stand before it.
  const qsizetype at = name.lastIndexOf(QStringLiteral("mitcad-links-"));
  return name.replace(at, qsizetype(12), QStringLiteral("mitcad-start"));
}

Received readForwarded(const QByteArray& bytes) {
  Received received;
  const qsizetype end = bytes.indexOf('\n');
  if (end < 0) {
    received.state = bytes.size() > kMaxForwardedBytes ? Received::State::TooLong : Received::State::Waiting;
    return received;
  }
  if (end > kMaxForwardedBytes) {
    received.state = Received::State::TooLong;
    return received;
  }
  QByteArray line = bytes.left(end);
  if (line.endsWith('\r')) {
    line.chop(1);
  }
  QStringDecoder decoder(QStringDecoder::Utf8);
  const QString text = decoder.decode(line);
  if (decoder.hasError() || text.contains(QChar(0))) {
    received.state = Received::State::NotText;
    return received;
  }
  received.state = Received::State::Link;
  received.link = text;
  return received;
}

bool cloudLinksOnIn(const QSettings& settings) { return settings.value(kOpenKey, true).toBool(); }
bool cloudLinksOn() { return cloudLinksOnIn(QSettings()); }
void setCloudLinksOnIn(QSettings& settings, bool on) { settings.setValue(kOpenKey, on); }
void setCloudLinksOn(bool on) {
  QSettings settings;
  setCloudLinksOnIn(settings, on);
}

bool cloudLinksAskIn(const QSettings& settings) { return settings.value(kAskKey, true).toBool(); }
bool cloudLinksAsk() { return cloudLinksAskIn(QSettings()); }
void setCloudLinksAskIn(QSettings& settings, bool ask) { settings.setValue(kAskKey, ask); }
void setCloudLinksAsk(bool ask) {
  QSettings settings;
  setCloudLinksAskIn(settings, ask);
}

Policy policyFor(bool cloudOn, bool linksOn, bool ask) {
  if (!cloudOn) {
    return Policy::CloudOff;
  }
  if (!linksOn) {
    return Policy::LinksOff;
  }
  return ask ? Policy::Ask : Policy::Open;
}

QString policyLog(Policy policy) {
  switch (policy) {
  case Policy::Ask:
    return QStringLiteral("ask");
  case Policy::Open:
    return QStringLiteral("open (no question)");
  case Policy::CloudOff:
    return QStringLiteral("refused (MitCad Cloud is off)");
  case Policy::LinksOff:
    return QStringLiteral("refused (links are off)");
  }
  return QString();
}

QString refusedText() {
  return tr("This link cannot be opened: it is not a MitCad Cloud link MitCad knows, so nothing was fetched.");
}

QString cloudOffText() {
  return tr("This link opens a project from MitCad Cloud, which is off. Turn it on in Preferences › MitCad Cloud "
            "(Connect to MitCad Cloud), then open the link again.");
}

QString cloudUnavailableText() { return tr("This version of MitCad does not open MitCad Cloud links."); }

QString linksOffText() {
  return tr("MitCad does not open MitCad Cloud links now. Preferences › Links › Open MitCad Cloud links turns "
            "them on.");
}

// Who and where, one whole sentence translated on its own.
QString confirmFrom(const QString& author, const QString& service) {
  return author.isEmpty() ? tr("From MitCad Cloud at %1.").arg(service)
                          : tr("By %1, from MitCad Cloud at %2.").arg(author, service);
}

QString designRowText(const QString& path) {
  // The path comes from the service and may have been written on Windows:
  // a backslash is a separator on every platform, so the row reads the
  // same everywhere (QDir::fromNativeSeparators converts only on Windows).
  QString text = path;
  text.replace(QLatin1Char('\\'), QLatin1Char('/'));
  while (text.startsWith(QLatin1Char('/'))) {
    text.remove(0, 1);
  }
  if (text.endsWith(QStringLiteral(".mitcad"), Qt::CaseInsensitive)) {
    text.chop(7);
  }
  return text;
}

QString copyPanelTitle() { return tr("MitCad Cloud Link"); }

QString copyAuthorLine(const QString& author) {
  return author.trimmed().isEmpty() ? QString() : tr("By %1").arg(author.trimmed());
}

QString copyLicenceLine(const QString& licence) {
  return licence.trimmed().isEmpty() ? tr("No license given") : tr("License: %1").arg(licence.trimmed());
}

QString copyPanelLog(const QStringList& paths, const QString& selected) {
  return QStringLiteral("Cloud link panel: shown, %1 designs (%2), selected %3")
      .arg(paths.size())
      .arg(logname::file(paths).join(QStringLiteral(" | ")),
           selected.isEmpty() ? QStringLiteral("none") : logname::file(selected));
}

QString cloudOffLessonText() {
  return tr("This link opens a lesson from MitCad Cloud, which is off. Turn it on in Preferences › MitCad Cloud "
            "(Connect to MitCad Cloud), then open the link again.");
}

QString confirmLessonQuestion(const QString& title) { return tr("Open the lesson “%1” from MitCad Cloud?").arg(title); }

QString confirmLessonWhat(const QString& course) {
  return tr("Its course “%1” is installed in Help › Tutorials or brought up to date, and the lesson starts in a "
            "design of its own.")
      .arg(course);
}

bool lessonQuestionShown(bool ask, bool courseTrusted) { return ask || !courseTrusted; }

QString confirmLessonDetail(const QString& author, const QString& service, const QString& course) {
  return confirmFrom(author, service) + QLatin1Char('\n') + confirmLessonWhat(course);
}

QString cloudOffComponentText() {
  return tr("This link opens a component from MitCad Cloud, which is off. Turn it on in Preferences › MitCad Cloud "
            "(Connect to MitCad Cloud), then open the link again.");
}

QString missingComponentText(const QString& code) {
  if (code == QLatin1String("library_missing")) {
    return tr("The Community library no longer has the component's library.");
  }
  if (code == QLatin1String("version_missing")) {
    return tr("The Community library does not offer this version of the component's library.");
  }
  if (code == QLatin1String("component_missing")) {
    return tr("This version of the library does not have the component.");
  }
  return {};
}

} // namespace mitcad::links
