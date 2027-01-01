// SPDX-License-Identifier: MIT
#include "EmptyList.hpp"

#include <QEvent>
#include <QKeySequence>
#include <QLabel>
#include <QPushButton>
#include <QVBoxLayout>

#include "PartFilters.hpp"

namespace mitcad {

EmptyText emptyList(const EmptyFacts& facts) {
  if (facts.lookingForNumber) {
    return {EmptyListNote::tr("Looking for a component with this part number…"),
            EmptyAction::None,
            {},
            QStringLiteral("the part number is looked for")};
  }
  if (!facts.problem.isEmpty()) {
    return {facts.problem, EmptyAction::None, {}, QStringLiteral("the libraries could not be read")};
  }
  // Without a component in the whole list no group, filter or search helps.
  if (!facts.nothing.isEmpty() && !facts.noLibrary) {
    return {facts.nothing, EmptyAction::None, {}, QStringLiteral("nothing fits")};
  }
  const EmptyText reading{EmptyListNote::tr("Reading the components from MitCad Cloud…"),
                          EmptyAction::None,
                          {},
                          QStringLiteral("the Community components are being read")};
  const EmptyText notReached{EmptyListNote::tr("MitCad Cloud could not be reached."),
                             EmptyAction::TryAgain,
                             EmptyListNote::tr("Try Again"),
                             QStringLiteral("the Community components were not read")};
  // What the Source filter hides is not what the user looks for in MitCad
  // Cloud.
  if (facts.communityOnly && (facts.reading || facts.notReached)) {
    return facts.reading ? reading : notReached;
  }
  if (facts.hiddenHere > 0) {
    //: %n components.
    return {EmptyListNote::tr("%n hidden by the filters", nullptr, facts.hiddenHere),
            EmptyAction::ShowAll,
            PartFilters::showAllLabel(),
            QStringLiteral("%1 hidden by the filters in %2").arg(facts.hiddenHere).arg(facts.group)};
  }
  if (facts.favorites && facts.search.isEmpty()) {
    //: %1 a shortcut: "Star a component (the star on its tile, or Ctrl+D)".
    return {EmptyListNote::tr("No favorites yet. Star a component (the star on its tile, or %1) to list it here.")
                .arg(QKeySequence(Qt::CTRL | Qt::Key_D).toString(QKeySequence::NativeText)),
            EmptyAction::None,
            {},
            QStringLiteral("no favorites")};
  }
  if (facts.toComeHere) {
    return facts.reading ? reading : notReached;
  }
  if (!facts.all && facts.elsewhere > 0) {
    //: %1 a group: "Nothing in Wood. 12 in all components".
    return {EmptyListNote::tr("Nothing in %1. %n in all components", nullptr, facts.elsewhere)
                .arg(facts.group),
            EmptyAction::AllComponents,
            EmptyListNote::tr("Show in All Components"),
            QStringLiteral("nothing in %1, %2 in all components").arg(facts.group).arg(facts.elsewhere)};
  }
  if (!facts.all && facts.hiddenElsewhere > 0) {
    return {EmptyListNote::tr("Nothing in %1. %n in all components, hidden by the filters", nullptr, facts.hiddenElsewhere)
                .arg(facts.group),
            EmptyAction::ShowAll,
            PartFilters::showAllLabel(),
            QStringLiteral("nothing in %1, %2 in all components hidden by the filters")
                .arg(facts.group)
                .arg(facts.hiddenElsewhere)};
  }
  if (facts.reading) {
    return reading;
  }
  if (facts.noLibrary) {
    return {EmptyListNote::tr("No component library is on this computer yet."),
            EmptyAction::Update,
            EmptyListNote::tr("Update"),
            QStringLiteral("nothing fetched yet, press Update")};
  }
  if (facts.notReached) {
    return notReached;
  }
  if (!facts.search.isEmpty()) {
    //: %1 the words searched for.
    return {EmptyListNote::tr("Nothing found for “%1”. Try fewer words, or a standard or a size alone.")
                .arg(facts.search),
            EmptyAction::None,
            {},
            QStringLiteral("nothing found")};
  }
  return {facts.all ? EmptyListNote::tr("No components.")
                    //: %1 a group.
                    : EmptyListNote::tr("No components in %1.").arg(facts.group),
          EmptyAction::None,
          {},
          QStringLiteral("no components in %1").arg(facts.group)};
}

EmptyListNote::EmptyListNote(QWidget* over) : QWidget(over) {
  setObjectName(QStringLiteral("partPickerEmpty"));
  auto* layout = new QVBoxLayout(this);
  m_text = new QLabel;
  m_text->setObjectName(QStringLiteral("partPickerEmptyText"));
  m_text->setTextFormat(Qt::PlainText);
  m_text->setWordWrap(true);
  m_text->setAlignment(Qt::AlignCenter);
  m_button = new QPushButton;
  m_button->setObjectName(QStringLiteral("partPickerEmptyButton"));
  m_button->setAutoDefault(false);
  layout->addStretch(1);
  layout->addWidget(m_text);
  layout->addSpacing(4);
  layout->addWidget(m_button, 0, Qt::AlignHCenter);
  layout->addStretch(2);
  connect(m_button, &QPushButton::clicked, this, [this] { emit pressed(m_action); });
  over->installEventFilter(this);
  hide();
}

void EmptyListNote::showText(const EmptyText& text) {
  m_text->setText(text.text);
  m_action = text.action;
  m_button->setText(text.button);
  m_button->setToolTip(text.action == EmptyAction::ShowAll ? PartFilters::showAllTip() : QString());
  m_button->setVisible(text.action != EmptyAction::None);
  place();
  show();
  raise();
}

void EmptyListNote::leaveTop(int height) {
  m_top = height;
  place();
}

void EmptyListNote::place() { setGeometry(parentWidget()->rect().adjusted(0, m_top, 0, 0)); }

void EmptyListNote::clear() { hide(); }

bool EmptyListNote::eventFilter(QObject* watched, QEvent* event) {
  if (watched == parent() && event->type() == QEvent::Resize) {
    place();
  }
  return QWidget::eventFilter(watched, event);
}

} // namespace mitcad
