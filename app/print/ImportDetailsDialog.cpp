// SPDX-License-Identifier: MIT
#include "ImportDetailsDialog.hpp"

#include <algorithm>
#include <utility>

#include <QClipboard>
#include <QDialogButtonBox>
#include <QGuiApplication>
#include <QFrame>
#include <QLabel>
#include <QScrollArea>
#include <QPoint>
#include <QPushButton>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/TestSync.hpp"
#include "../platform/MacDialogs.hpp"

namespace mitcad {

ImportDetailsDialog::ImportDetailsDialog(const PrintImportSummary& summary, QWidget* parent)
    : QDialog(parent), m_report(summary.details) {
  build(tr("Import Details"), summary.title, summary.sections);
}

ImportDetailsDialog::ImportDetailsDialog(const MessageDetails& details, QWidget* parent)
    : QDialog(parent), m_log(details.log.isEmpty() ? QStringLiteral("Details") : details.log),
      m_report(details.text()) {
  build(details.window.isEmpty() ? tr("Details") : details.window, details.title, details.sections);
}

void ImportDetailsDialog::build(const QString& window, const QString& title,
                                const QVector<QPair<QString, QStringList>>& sections) {
  setWindowTitle(window);
  auto* layout = new QVBoxLayout(this);
  // A read-only view, not a text field (mitcad#655): the title, then each
  // section that has something under its heading.
  QStringList html{title.toHtmlEscaped()};
  for (const auto& [heading, entries] : sections) {
    QStringList escaped;
    for (const QString& entry : entries) {
      escaped << entry.toHtmlEscaped();
    }
    html << (heading.isEmpty() ? escaped.join(QStringLiteral("<br>"))
                               : QStringLiteral("<b>%1</b><br>%2").arg(heading.toHtmlEscaped(), escaped.join(QStringLiteral("<br>"))));
  }
  auto* text = new QLabel(html.join(QStringLiteral("<br><br>")));
  text->setTextFormat(Qt::RichText);
  text->setWordWrap(true);
  text->setTextInteractionFlags(Qt::TextSelectableByMouse);
  text->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  text->setContentsMargins(4, 4, 4, 4);
  auto* scroll = new QScrollArea;
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setWidget(text);
  layout->addWidget(scroll, 1);
  auto* buttons = new QDialogButtonBox;
  m_copy = new QPushButton(tr("&Copy"));
  m_close = new QPushButton(tr("Close"));
  buttons->addButton(m_copy, QDialogButtonBox::ActionRole);
  buttons->addButton(m_close, QDialogButtonBox::RejectRole);
  layout->addWidget(buttons);
  mac::styleDialogButtons(buttons, m_close);
  mac::styleDialog(this);
  connect(m_copy, &QPushButton::clicked, this, [this] {
    QGuiApplication::clipboard()->setText(m_report);
    qDebug().noquote() << QStringLiteral("%1 copied").arg(m_log);
  });
  connect(m_close, &QPushButton::clicked, this, &QDialog::reject);
  // As large as the report (mitcad#655), up to a height that scrolls.
  constexpr int kTextWidth = 460;
  const int textHeight = text->heightForWidth(kTextWidth) + 16;
  resize(kTextWidth + 48, std::min(textHeight + buttons->sizeHint().height() + 40, 560));
}

void ImportDetailsDialog::showReport(const PrintImportSummary& summary, QWidget* parent) {
  if (summary.details.isEmpty()) {
    return;
  }
  ImportDetailsDialog dialog(summary, parent);
  present(dialog, summary.details);
}

void ImportDetailsDialog::showDetails(const MessageDetails& details, QWidget* parent) {
  if (details.isEmpty()) {
    return;
  }
  ImportDetailsDialog dialog(details, parent);
  present(dialog, details.text());
}

void ImportDetailsDialog::present(ImportDetailsDialog& dialog, const QString& report) {
  // Logged here, not while painting: the tests read the report from it.
  const QStringList lines = report.split(QLatin1Char('\n'));
  qDebug().noquote() << QStringLiteral("%1 opened: %2 lines").arg(dialog.m_log).arg(lines.size());
  for (const QString& line : lines) {
    qDebug().noquote() << QStringLiteral("%1: %2").arg(dialog.m_log, line);
  }
  prepareModal(&dialog);
  execDialog(&dialog);
  qDebug().noquote() << QStringLiteral("%1 closed").arg(dialog.m_log);
}

void ImportDetailsDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void ImportDetailsDialog::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible() || parentWidget() == nullptr) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
  const std::pair<const char*, QPushButton*> buttons[] = {{"copy", m_copy}, {"close", m_close}};
  for (const auto& [name, button] : buttons) {
    const QPoint at = button->mapToGlobal(button->rect().center()) - origin;
    qDebug().noquote() << QStringLiteral("%1 %2 at %3,%4")
                              .arg(m_log, QString::fromLatin1(name))
                              .arg(at.x())
                              .arg(at.y());
  }
}

} // namespace mitcad
