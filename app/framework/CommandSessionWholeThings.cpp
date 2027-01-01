// SPDX-License-Identifier: MIT
// CommandSession: a selection input whose picks are whole things that the
// view has no item of its own for (InputDef::wholeThings, mitcad#7845:
// Delete's components with their bodies and Build operations). The hover
// shows whole what a click takes, the hold-button list has every such thing
// at the place, a click where the input takes nothing is refused in words,
// and the choice of what a click takes (InputDef::takenWhile) and the input
// that takes the picks go together.
#include <exception>
#include <optional>
#include <utility>
#include <vector>

#include <QColor>
#include <QString>
#include <QStringList>
#include <QtLogging>

#include <BRep_Builder.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>

#include "../mcp/LogNames.hpp"
#include "CommandSession.hpp"
#include "InputPicks.hpp"
#include "Theme.hpp"

namespace mitcad {
namespace {

// Whether there is anything of a shape to draw: a feature without faces gives
// an empty compound.
bool drawable(const TopoDS_Shape& shape) {
  return !shape.IsNull() &&
         (TopExp_Explorer(shape, TopAbs_VERTEX).More() || TopExp_Explorer(shape, TopAbs_FACE).More());
}

} // namespace

void CommandSession::showWholeThing(const InputDef& input, const SelectionItem& item) {
  if (item.isValid() && m_host.modelBusy()) {
    return; // the next move asks again: what is there is read from the model
  }
  SelectionItem thing;
  if (item.isValid() && acceptsNow(&input, item)) {
    try {
      const Selection there = input.wholeThings->at(item, m_state, m_host);
      if (!there.isEmpty()) {
        thing = there.first();
      }
    } catch (const std::exception&) {
      thing = SelectionItem(); // the model could not tell: nothing shown
    }
  }
  hoverWholeThing(input, thing);
}

void CommandSession::hoverWholeThing(const InputDef& input, const SelectionItem& thing) {
  const QString key = thing.isValid() ? QStringLiteral("whole|%1|%2|%3")
                                            .arg(static_cast<int>(thing.kind))
                                            .arg(thing.owner, thing.occurrence)
                                      : QString();
  if (key == m_chainKey) {
    return;
  }
  m_chainKey = key;
  m_chainShape = thing.isValid()
                     ? shapeLogged(input.wholeThings->drawn(thing, m_host), QStringLiteral("Hover draws"))
                     : TopoDS_Shape();
  m_host.viewer().setHoverChain(m_chainShape); // of no one body
  // For UI tests: what a click takes, and when nothing of it is drawn.
  m_loggedHover = thing.isValid() ? QStringLiteral("Hover whole: %1 [%2]")
                                        .arg(thing.logDescription(), input.wholeThings->name(thing, m_host)) +
                                        (m_chainShape.IsNull() ? QStringLiteral(" not drawn") : QString())
                                  : QStringLiteral("Hover whole: nothing");
  qDebug().noquote() << m_loggedHover;
}

QColor CommandSession::activeHoverColor() const {
  const InputDef* input = activeInput();
  return input != nullptr && input->wholeThings ? viewColor(ColorRole::Hover, false)
                                                : m_presenter->colorOf(m_active).lighter(130);
}

void CommandSession::listWholeThings(const InputDef* input) {
  OcctViewer& viewer = m_host.viewer();
  if (input == nullptr || !input->wholeThings) {
    viewer.setPickListThings(std::nullopt);
    return;
  }
  OcctViewer::PickListThings things;
  things.at = [this, input](const SelectionItem& item) {
    try {
      return input->wholeThings->at(item, m_state, m_host);
    } catch (const std::exception&) {
      return Selection();
    }
  };
  things.name = [this, input](const SelectionItem& item) { return input->wholeThings->name(item, m_host); };
  things.hovered = [this, input](const SelectionItem& thing) {
    if (!m_done) {
      hoverWholeThing(*input, thing);
    }
  };
  viewer.setPickListThings(std::move(things));
}

void CommandSession::refuseWholeThing(const InputDef& input, const SelectionItem& item) {
  const QString why = input.wholeThings->none(item, m_host);
  qDebug().noquote() << QStringLiteral("%1 %2: %3 not taken: %4")
                            .arg(m_def.name, input.label, item.logDescription(), logname::text(why));
  m_host.showHint(why);
  showPanelMessage(why, NoticeLevel::Hint); // until the inputs change
}

QStringList CommandSession::wordsOfPicks(const InputDef& input, const Selection& items) const {
  if (!input.wholeThings) {
    return pickWords(items, [this](const SelectionItem& item) { return m_host.itemText(item); });
  }
  QStringList words;
  words.reserve(items.size());
  for (const SelectionItem& item : items) {
    words << input.wholeThings->name(item, m_host);
  }
  return words;
}

TopoDS_Shape CommandSession::shapeOfPick(const InputDef& input, const SelectionItem& item) const {
  return input.wholeThings ? shapeOfItems(input.wholeThings->drawn(item, m_host)) : m_host.itemShape(item);
}

TopoDS_Shape CommandSession::shapeOfItems(const Selection& items) const {
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  bool any = false;
  for (const SelectionItem& item : items) {
    const TopoDS_Shape shape = m_host.itemShape(item);
    if (drawable(shape)) {
      builder.Add(compound, shape);
      any = true;
    }
  }
  return any ? TopoDS_Shape(compound) : TopoDS_Shape();
}

std::vector<std::pair<SelectionItem, TopoDS_Shape>> CommandSession::shapesLogged(const Selection& items,
                                                                                 const QString& what) const {
  std::vector<std::pair<SelectionItem, TopoDS_Shape>> shapes;
  QStringList drawn;
  QStringList undrawn;
  for (const SelectionItem& item : items) {
    const TopoDS_Shape shape = m_host.itemShape(item);
    const bool shown = drawable(shape);
    if (shown) {
      shapes.emplace_back(item, shape);
    }
    (shown ? drawn : undrawn)
        << item.logDescription() +
               (item.geometry.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(item.geometry));
  }
  const auto listed = [](const QStringList& descriptions) {
    return descriptions.isEmpty() ? QStringLiteral("none") : descriptions.join(QStringLiteral("; "));
  };
  qDebug().noquote() << QStringLiteral("%1: %2; not drawn: %3")
                            .arg(what, logname::text(listed(drawn)), logname::text(listed(undrawn)));
  return shapes;
}

TopoDS_Shape CommandSession::shapeLogged(const Selection& items, const QString& what) const {
  const auto shapes = shapesLogged(items, what);
  if (shapes.empty()) {
    return TopoDS_Shape();
  }
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  for (const auto& [item, shape] : shapes) {
    builder.Add(compound, shape);
  }
  return compound;
}

Selection CommandSession::wholeThingsOnce(const Selection& items) const {
  const InputDef* input = activeInput();
  if (items.size() < 2 || input == nullptr || !input->wholeThings || m_host.modelBusy()) {
    return items;
  }
  Selection once;
  Selection things;
  for (const SelectionItem& item : items) {
    const SelectionItem thing = acceptsNow(input, item) ? input->takenIn(item, m_state, m_host) : SelectionItem();
    if (thing.isValid()) {
      if (things.contains(thing)) {
        continue;
      }
      things.append(thing);
    }
    once.append(item);
  }
  return once;
}

QString CommandSession::inputTakenNow() const {
  for (const Slot& slot : slotsOf(true)) {
    const auto& [choice, option] = slot.def->takenWhile;
    if (!choice.isEmpty() && m_state.choice(choice) == option) {
      return slot.key;
    }
  }
  return QString();
}

void CommandSession::chooseTaken(const InputDef& input) {
  const auto& [choice, option] = input.takenWhile;
  if (choice.isEmpty() || m_state.choice(choice) == option) {
    return;
  }
  m_state.setChoice(choice, option);
  if (const auto slot = slotOf(choice)) {
    qDebug().noquote() << QStringLiteral("%1: %2 = %3, its picks chosen").arg(m_def.name, slot->def->label, option);
  }
  if (m_presenter) {
    m_presenter->refresh(m_state);
  }
}

} // namespace mitcad
