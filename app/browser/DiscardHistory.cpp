// SPDX-License-Identifier: MIT
#include "DiscardHistory.hpp"

#include <exception>

#include <QCheckBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QPalette>
#include <QPushButton>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "DocumentHost.hpp"

namespace mitcad {
namespace {

struct Text {
  Q_DECLARE_TR_FUNCTIONS(DiscardHistory)
};

// The model's plan for the component (empty: the root), or `blocked`
// with why it cannot run.
QJsonObject planOf(const DocumentHost& host, const QString& component, bool flatten, bool oneBody) {
  try {
    return host.model().queryObject({{QStringLiteral("query"), QStringLiteral("discard_history")},
                                     {QStringLiteral("component"), component},
                                     {QStringLiteral("flatten"), flatten},
                                     {QStringLiteral("one_body_per_component"), flatten && oneBody}});
  } catch (const std::exception& e) {
    return {{QStringLiteral("blocked"), QString::fromUtf8(e.what())}};
  }
}

QLabel* wrapped(const QString& text, QWidget* parent) {
  auto* label = new QLabel(text, parent);
  label->setTextFormat(Qt::PlainText);
  label->setWordWrap(true);
  return label;
}

} // namespace

QString discardHistoryText() { return Text::tr("Discard History…"); }

QString discardHistoryLostText(const QJsonObject& plan) {
  const auto count = [&plan](const char* key) { return plan.value(QLatin1String(key)).toInt(); };
  QStringList removed;
  if (const int n = count("features"); n > 0) {
    removed << Text::tr("%n feature(s)", nullptr, n);
  }
  if (const int n = count("sketches"); n > 0) {
    removed << Text::tr("%n sketch(es)", nullptr, n);
  }
  if (const int n = count("construction"); n > 0) {
    removed << Text::tr("%n construction plane(s), axis/axes or point(s)", nullptr, n);
  }
  if (const int n = count("assembly_features"); n > 0) {
    removed << Text::tr("%n joint(s) or other assembly feature(s)", nullptr, n);
  }
  QStringList lost;
  lost << (removed.isEmpty() ? Text::tr("No feature is removed.")
                             : Text::tr("Removed: %1.").arg(removed.join(QStringLiteral(", "))));
  if (const int n = count("occurrences"); n > 0) {
    lost << Text::tr("%n placed component(s) go; their bodies stay where they are.", nullptr, n);
  }
  if (const int n = count("suppressed"); n > 0) {
    lost << Text::tr("%n of them suppressed: that work will be lost.", nullptr, n);
  }
  if (const int n = count("after_marker"); n > 0) {
    lost << Text::tr("%n of them after the timeline marker: that work will be lost.", nullptr, n);
  }
  QStringList bodies;
  if (const int n = count("new_bodies"); n > 0) {
    bodies << Text::tr("%n body(s) will be kept without history.", nullptr, n);
  }
  if (const int n = count("kept_bodies"); n > 0) {
    bodies << Text::tr("%n body(s) without history already stay as they are.", nullptr, n);
  }
  QStringList alone;
  if (const int n = count("sheet_bodies"); n > 0) {
    alone << Text::tr("%n sheet metal body(s) keep the features their flat patterns are built from.", nullptr, n);
  }
  if (const int n = count("build_parts"); n > 0) {
    alone << Text::tr("%n BUILD part(s) keep the features that make them.", nullptr, n);
  }
  if (const int n = count("kept_components"); n > 0) {
    alone << Text::tr("%n linked, library, BUILD or sheet metal component(s) stay placed where they are.", nullptr,
                      n);
  }
  QStringList paragraphs{lost.join(QLatin1Char(' '))};
  if (!bodies.isEmpty()) {
    paragraphs << bodies.join(QLatin1Char(' '));
  }
  if (!alone.isEmpty()) {
    paragraphs << Text::tr("Left alone: %1").arg(alone.join(QLatin1Char(' ')));
  }
  return paragraphs.join(QStringLiteral("\n\n"));
}

void discardHistory(DocumentHost& host, QWidget* parent, const QString& component) {
  if (!host.canChangeModel()) {
    const QString readOnly = host.readOnlyReason();
    host.showStatus(readOnly.isEmpty() ? host.changeBlockedReason() : readOnly, NoticeLevel::Error);
    return;
  }
  const QString target = component == QStringLiteral("C0") ? QString() : component;
  const QString logged = target.isEmpty() ? QStringLiteral("the root") : target;
  // The model's check first, which changes nothing: a component it refuses
  // with Flatten too is not asked about.
  const QJsonObject plain = planOf(host, target, false, false);
  const QJsonObject flattened = planOf(host, target, true, false);
  const QString blocked = plain.value(QStringLiteral("blocked")).toString();
  const QString flattenBlocked = flattened.value(QStringLiteral("blocked")).toString();
  if (!blocked.isEmpty() && !flattenBlocked.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Discard History of %1 blocked: %2").arg(logged, logname::text(blocked));
    host.showStatus(modelMessage(blocked), NoticeLevel::Warning);
    return;
  }
  const QString name = (blocked.isEmpty() ? plain : flattened).value(QStringLiteral("name")).toString();

  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("discard history"));
  dialog.setWindowTitle(Text::tr("Discard History"));
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(wrapped(Text::tr("Discard the history of %1?").arg(name), &dialog));
  QLabel* details = wrapped(discardHistoryLostText(plain), &dialog);
  layout->addWidget(details);
  auto* flatten = new QCheckBox(Text::tr("Flatten"), &dialog);
  layout->addWidget(flatten);
  QLabel* flattenHelp =
      wrapped(Text::tr("The bodies of every visible component placed inside it, where they are now, become its "
                       "own bodies; the placed components, their joints, rigid groups and patterns go. This "
                       "changes the structure; it does not make the design faster: a component placed many "
                       "times is stored and drawn once now, and flattened it is stored and drawn once per "
                       "placement, so the design can get larger and slower."),
              &dialog);
  flattenHelp->setForegroundRole(QPalette::PlaceholderText);
  layout->addWidget(flattenHelp);
  auto* oneBody = new QCheckBox(Text::tr("One body per component"), &dialog);
  oneBody->setToolTip(Text::tr("Each placed component's bodies become one body, so fewer objects are drawn."));
  oneBody->setEnabled(false);
  layout->addWidget(oneBody);
  if (!flattenBlocked.isEmpty()) {
    flatten->setEnabled(false);
    flatten->setToolTip(modelMessage(flattenBlocked));
  }
  auto* buttons = new QDialogButtonBox(&dialog);
  QPushButton* discard = buttons->addButton(Text::tr("Discard History"), QDialogButtonBox::AcceptRole);
  buttons->addButton(QDialogButtonBox::Cancel);
  discard->setDefault(true);
  layout->addWidget(buttons);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  // Flatten's plan says what it takes once it is chosen, or why it cannot
  // run so (mitcad#7759).
  const auto update = [&host, target, plain, details, flatten, oneBody, discard] {
    oneBody->setEnabled(flatten->isChecked());
    const QJsonObject plan = flatten->isChecked() ? planOf(host, target, true, oneBody->isChecked()) : plain;
    const QString refused = plan.value(QStringLiteral("blocked")).toString();
    details->setText(refused.isEmpty() ? discardHistoryLostText(plan) : modelMessage(refused));
    discard->setEnabled(refused.isEmpty());
  };
  QObject::connect(flatten, &QCheckBox::toggled, &dialog, update);
  QObject::connect(oneBody, &QCheckBox::toggled, &dialog, update);
  if (blocked.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Discard History of %1? %2")
                              .arg(name, plain.value(QStringLiteral("lost")).toString());
  } else {
    // Only Flatten can run (mitcad#7786): the reason stands in place of what
    // is lost until it is chosen.
    update();
    flatten->setFocus();
    qDebug().noquote() << QStringLiteral("Discard History of %1 only with Flatten: %2")
                              .arg(name, logname::text(blocked));
  }
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Discard History of %1 cancelled").arg(name);
    return;
  }
  const bool flat = flatten->isChecked();
  QJsonObject result;
  if (!host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("discard_history")},
                             {QStringLiteral("component"), target},
                             {QStringLiteral("flatten"), flat},
                             {QStringLiteral("one_body_per_component"), flat && oneBody->isChecked()}},
                            &result)) {
    qDebug().noquote() << QStringLiteral("Discard History of %1 refused: %2")
                              .arg(name, logname::text(host.lastError()));
    return;
  }
  qDebug().noquote() << QStringLiteral("Discarded the history of %1%2: %3 new and %4 kept bodies without history")
                            .arg(name, flat ? QStringLiteral(" (flattened)") : QString())
                            .arg(result.value(QStringLiteral("new_bodies")).toInt())
                            .arg(result.value(QStringLiteral("kept_bodies")).toInt());
}

} // namespace mitcad
