// SPDX-License-Identifier: MIT
#include "FavoriteParametersCard.hpp"

#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../forms/FormData.hpp"
#include "../forms/ParameterForm.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/IdleCall.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "ConfigurationsData.hpp"
#include "DocumentHost.hpp"

namespace mitcad {
namespace {

// A `configure` command's one value as the card's log names it: a text as
// it is, a number as the form writes it, a boolean on or off, null the
// formula.
QString valueText(const QJsonValue& value) {
  if (value.isString()) {
    return value.toString();
  }
  if (value.isBool()) {
    return value.toBool() ? QStringLiteral("on") : QStringLiteral("off");
  }
  if (value.isDouble()) {
    return forms::numberText(value.toDouble());
  }
  return QStringLiteral("the formula");
}

} // namespace

FavoriteParametersCard::FavoriteParametersCard(DocumentHost& host, QWidget* parent) : QWidget(parent), m_host(host) {
  setObjectName(QStringLiteral("favoriteParametersCard"));
  m_layout = new QVBoxLayout(this);
  m_layout->setContentsMargins(0, 0, 0, 0);
  m_layout->setSpacing(8);
  // Without published parameters: how to publish them, and the window that
  // does it.
  m_empty = new QWidget(this);
  m_empty->setObjectName(QStringLiteral("favoriteParametersEmpty"));
  auto* empty = new QVBoxLayout(m_empty);
  empty->setContentsMargins(0, 0, 0, 0);
  empty->setSpacing(8);
  auto* hint = new QLabel(tr("Publish parameters with the ★ of the Parameters window to edit them here."), m_empty);
  hint->setWordWrap(true);
  setRoleStyleSheet(hint, quietTextRole());
  empty->addWidget(hint);
  auto* open = new CapsuleButton(tr("Open Parameters…"), false, m_empty);
  open->setObjectName(QStringLiteral("favoriteParametersOpen"));
  open->setToolTip(tr("Opens the Parameters window, whose ★ column publishes parameters"));
  connect(open, &QToolButton::clicked, this, [this] {
    qDebug().noquote() << QStringLiteral("Favorite parameters: Open Parameters");
    emit openParametersRequested();
  });
  empty->addWidget(open, 0, Qt::AlignLeft);
  m_openButton = open;
  m_layout->addWidget(m_empty);
  // The design's form, compact (docs/ui-conventions.md, "A parameter
  // form"): its edits run here, one undo step each.
  m_form = new ParameterForm([this](const QJsonObject& command) {
    // Out of the control's own handling: the command refreshes the form.
    afterEventWhenIdle(m_host, this, [this, command] { run(command); });
  });
  m_form->setObjectName(QStringLiteral("favoriteParametersForm"));
  m_form->setCompact(true);
  m_form->setLogName(QStringLiteral("Favorite parameters"));
  m_form->hide();
  m_layout->addWidget(m_form);
  connect(m_form, &ParameterForm::layoutChanged, this, [this] {
    emit contentChanged();
    TestSync::singleShot(0, this, [this] { logLayout(); });
  });
  m_layout->addStretch(1);
  new PlaceWatcher(this, [this] { logLayout(); });
}

void FavoriteParametersCard::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  if (m_stale) {
    TestSync::singleShot(0, this, [this] { refresh(); });
  }
}

void FavoriteParametersCard::refresh() {
  if (!isVisible()) {
    m_stale = true;
    return;
  }
  if (m_host.modelBusy()) {
    // Not while a job computes the model (it owns the document).
    m_stale = true;
    m_host.whenIdle(this, [this] { refresh(); });
    return;
  }
  m_stale = false;
  QJsonObject form;
  try {
    form = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("form")}});
  } catch (const std::exception&) {
    // A model that cannot give its form: nothing to edit.
    form = QJsonObject();
  }
  m_form->setPictureFolder(m_host.documentFolder());
  m_form->setForm(form);
  const bool none = m_form->form().isEmpty();
  m_empty->setVisible(none);
  m_form->setVisible(!none);
  const QString logged = none ? QStringLiteral("none") : forms::formLog(m_form->form());
  if (logged != m_loggedState) {
    m_loggedState = logged;
    qDebug().noquote() << QStringLiteral("Favorite parameters card: %1").arg(logged);
  }
  emit contentChanged();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

void FavoriteParametersCard::run(const QJsonObject& command) {
  const QJsonObject values = command.value(QStringLiteral("values")).toObject();
  const QString name = values.isEmpty() ? command.value(QStringLiteral("name")).toString() : values.begin().key();
  const QString value = values.isEmpty() ? name : valueText(values.begin().value());
  QString blocked = m_host.readOnlyReason();
  if (blocked.isEmpty() && !m_host.canChangeModel()) {
    blocked = m_host.changeBlockedReason();
  }
  if (!blocked.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Favorite parameter %1 refused: %2: %3")
                              .arg(name, value, logname::text(blocked));
    refresh();
    m_form->showRefusal(blocked);
    return;
  }
  QJsonObject result;
  if (m_host.runModelCommand(command, &result)) {
    refresh();
    m_form->showResult(result);
    // A result answers `refused` (null or empty) also when nothing was
    // refused: only a refusal read from it is one.
    if (configurations::readRefusal(result.value(QStringLiteral("refused")))) {
      qDebug().noquote() << QStringLiteral("Favorite parameter %1 refused: %2: %3")
                                .arg(name, value, logname::text(m_form->noticeText()));
      return;
    }
    const forms::Field* field = m_form->form().field(name);
    qDebug().noquote() << QStringLiteral("Favorite parameter %1 set: %2 = %3")
                              .arg(name, value, field != nullptr ? field->text : QString());
  } else if (m_host.lastCancelled()) {
    // Cancelled while it computed: no refusal, the form shows the value as
    // it still is.
    qDebug().noquote() << QStringLiteral("Favorite parameter %1 cancelled: %2").arg(name, value);
    refresh();
  } else {
    // The model's reason as the form's error notice; the parameter keeps
    // its value.
    const QString problem = mitcad::modelMessage(m_host.lastError());
    qDebug().noquote() << QStringLiteral("Favorite parameter %1 refused: %2: %3")
                              .arg(name, value, logname::text(problem));
    refresh();
    m_form->showRefusal(problem);
  }
}

int FavoriteParametersCard::contentHeight() const {
  if (m_layout->hasHeightForWidth() && width() > 0) {
    return m_layout->totalHeightForWidth(width());
  }
  return sizeHint().height();
}

void FavoriteParametersCard::logLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  m_form->logPlaces(GlassCard::hostWindow(this));
  QString line;
  if (m_openButton != nullptr && m_openButton->isVisible()) {
    const QPoint at = GlassCard::mapToHost(m_openButton, m_openButton->rect().center());
    line = QStringLiteral("Favorite parameters open at %1,%2").arg(at.x()).arg(at.y());
  }
  if (line != m_logged) {
    m_logged = line;
    if (!line.isEmpty()) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
