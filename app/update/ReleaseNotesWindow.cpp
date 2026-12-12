// SPDX-License-Identifier: MIT
#include "ReleaseNotesWindow.hpp"

#include <utility>

#include <QDialogButtonBox>
#include <QFontMetrics>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QStringList>
#include <QTextBrowser>
#include <QTextDocument>
#include <QUrl>
#include <QVBoxLayout>
#include <QVariant>
#include <QtLogging>

namespace mitcad {
namespace {

// Notes as written on the release server: nothing they name is loaded (no
// remote or local image, no style sheet); links go to the browser.
class NotesBrowser : public QTextBrowser {
public:
  using QTextBrowser::QTextBrowser;

  QVariant loadResource(int, const QUrl&) override { return QVariant(); }
};

// A link's address in Markdown's <…> form: encoded, so that it holds no
// space or angle bracket.
QString linkTarget(const QString& url) { return QString::fromLatin1(QUrl(url).toEncoded()); }

} // namespace

ReleaseNotesList releaseNotesFromJson(const QString& json) {
  ReleaseNotesList list;
  const QJsonObject answer = QJsonDocument::fromJson(json.toUtf8()).object();
  for (const QJsonValue& value : answer.value(QStringLiteral("releases")).toArray()) {
    const QJsonObject release = value.toObject();
    ReleaseNoteEntry entry;
    entry.version = release.value(QStringLiteral("version")).toString();
    entry.date = release.value(QStringLiteral("date")).toString();
    entry.page = release.value(QStringLiteral("page")).toString();
    entry.body = release.value(QStringLiteral("body")).toString();
    if (!entry.version.isEmpty()) {
      list.releases.append(entry);
    }
  }
  list.more = answer.value(QStringLiteral("more")).toBool();
  return list;
}

ReleaseNotesWindow::ReleaseNotesWindow(const QString& installed, const ReleaseNotesList& list,
                                       std::function<void(const QUrl&)> openUrl, QWidget* parent)
    : QDialog(parent), m_openUrl(std::move(openUrl)) {
  setObjectName(QStringLiteral("releaseNotesWindow"));
  setWindowTitle(title(installed));
  setModal(false);
  auto* layout = new QVBoxLayout(this);
  m_browser = new NotesBrowser(this);
  m_browser->setObjectName(QStringLiteral("releaseNotesText"));
  m_browser->setOpenLinks(false);
  m_browser->setReadOnly(true);
  // GitHub's Markdown without its HTML: markup in the notes is shown as
  // text, never read as HTML.
  QTextDocument::MarkdownFeatures features(QTextDocument::MarkdownDialectGitHub);
  features |= QTextDocument::MarkdownNoHTML;
  m_browser->document()->setMarkdown(markdown(list), features);
  connect(m_browser, &QTextBrowser::anchorClicked, this, &ReleaseNotesWindow::linkClicked);
  layout->addWidget(m_browser, 1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close, this);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);
  const QFontMetrics metrics = fontMetrics();
  resize(metrics.averageCharWidth() * 96, metrics.lineSpacing() * 36);
}

QString ReleaseNotesWindow::title(const QString& installed) { return tr("Release Notes Since %1").arg(installed); }

QString ReleaseNotesWindow::markdown(const ReleaseNotesList& list) {
  QStringList sections;
  for (const ReleaseNoteEntry& release : list.releases) {
    QString section = QStringLiteral("## %1\n\n").arg(tr("MitCad %1").arg(release.version));
    QStringList facts;
    if (!release.date.isEmpty()) {
      facts << tr("Released %1").arg(release.date);
    }
    if (!release.page.isEmpty()) {
      facts << QStringLiteral("[%1](<%2>)").arg(tr("Release page"), linkTarget(release.page));
    }
    if (!facts.isEmpty()) {
      section += facts.join(QStringLiteral(" · ")) + QStringLiteral("\n\n");
    }
    const QString body = release.body.trimmed();
    section += body.isEmpty() ? QStringLiteral("*%1*").arg(tr("No notes were written for this release.")) : body;
    sections << section;
  }
  if (list.more) {
    sections << QStringLiteral("[%1](<%2>)").arg(tr("Older releases are on the releases page"),
                                                 QString::fromLatin1(kAllReleasesUrl));
  }
  return sections.join(QStringLiteral("\n\n---\n\n")) + QLatin1Char('\n');
}

QString ReleaseNotesWindow::describe(const QString& installed, const ReleaseNotesList& list) {
  QStringList versions;
  for (const ReleaseNoteEntry& release : list.releases) {
    versions << release.version;
  }
  return QStringLiteral("Release notes window: %1: %2%3")
      .arg(title(installed), versions.join(QStringLiteral(", ")),
           list.more ? QStringLiteral("; older releases on the releases page") : QString());
}

void ReleaseNotesWindow::linkClicked(const QUrl& url) {
  // Only a web page: a relative link or another scheme in the notes leads
  // nowhere here.
  if (url.scheme() != QStringLiteral("https") && url.scheme() != QStringLiteral("http")) {
    qInfo().noquote() << QStringLiteral("Release notes window: a link that is not a web address, not opened");
    return;
  }
  qInfo().noquote() << QStringLiteral("Release notes window: link %1").arg(QString::fromLatin1(url.toEncoded()));
  if (m_openUrl) {
    m_openUrl(url);
  }
}

} // namespace mitcad
