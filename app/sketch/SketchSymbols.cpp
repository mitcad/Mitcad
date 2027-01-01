// SPDX-License-Identifier: MIT
// Symbols of the Symbol Library in a sketch (mitcad#6225; app/COMMANDS.md
// "The Symbol Library"): Add Symbol's tool puts the chosen symbol on the
// pointer by its base point and places one with every click (Esc ends it);
// the base point of Export as Symbol is clicked with the drawing tools'
// snaps; Update from Library brings the selected symbol's block, with every
// instance of it, up to its library's present form.
#include "SketchController.hpp"

#include <cmath>
#include <functional>
#include <memory>
#include <utility>
#include <vector>

#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>
#include <QString>
#include <QStringList>
#include <QtLogging>

#include "../framework/ModelMessages.hpp"
#include "SketchTool.hpp"
#include "ToolSupport.hpp"

namespace mitcad::sketch {
namespace {

constexpr double kPi = 3.14159265358979323846;

V2 turned(const V2& p, double angle) {
  const double c = std::cos(angle);
  const double s = std::sin(angle);
  return V2{c * p.x - s * p.y, s * p.x + c * p.y};
}

// Add Symbol: the symbol at the pointer, turned by Space, the tool's menu
// or the typed angle; a click, or typed X and Y with Enter, places it and
// the next is ready.
class AddSymbolTool : public SketchTool {
public:
  AddSymbolTool(SketchController& controller, QString key, QString shown, const QJsonObject& picture)
      : SketchTool(controller), m_key(std::move(key)), m_shown(std::move(shown)) {
    for (const QJsonValue& line : picture.value(QStringLiteral("outline")).toArray()) {
      std::vector<V2> points;
      for (const QJsonValue& p : line.toArray()) {
        const QJsonArray at = p.toArray();
        points.push_back(V2{at.at(0).toDouble(), at.at(1).toDouble()});
      }
      if (points.size() >= 2) {
        m_outline.push_back(std::move(points));
      }
    }
  }

  QString name() const override { return QObject::tr("Add Symbol"); }

  void start() override {
    askPlace();
    m_c.hint(QObject::tr("%1: click where its base point goes, or type X and Y and press Enter; type Rotate, or "
                         "press Space, to turn it. Esc ends.")
                 .arg(m_shown));
  }

  void move(const Snap& snap) override {
    m_at = snap.at;
    m_c.setLive(QStringLiteral("x"), m_at.x);
    m_c.setLive(QStringLiteral("y"), m_at.y);
  }

  void press(const Snap& snap) override { place(target(snap.at)); }

  bool confirm() override {
    place(target(m_at));
    return true;
  }

  std::vector<ToolMenuEntry> menu(const Snap& /*snap*/) override {
    ToolMenuEntry quarter;
    quarter.text = QObject::tr("Rotate 90°");
    quarter.run = [this] { turnQuarter(); };
    return {quarter};
  }

  bool key(int key, Qt::KeyboardModifiers modifiers) override { return turnKey(key, modifiers); }
  bool viewKey(int key, Qt::KeyboardModifiers modifiers) override { return turnKey(key, modifiers); }

  void paint(ToolPreview& preview) const override {
    const V2 at = target(m_at);
    const double a = angle();
    for (const std::vector<V2>& line : m_outline) {
      std::vector<V2> placed;
      placed.reserve(line.size());
      for (const V2& p : line) {
        placed.push_back(at + turned(p, a));
      }
      preview.add(std::move(placed));
    }
    preview.points.push_back(at);
  }

private:
  void askPlace() {
    m_c.setFields({{QStringLiteral("x"), QObject::tr("X"), FieldSpec::Kind::Length},
                   {QStringLiteral("y"), QObject::tr("Y"), FieldSpec::Kind::Length},
                   FieldSpec(QStringLiteral("angle"), QObject::tr("Rotate"), FieldSpec::Kind::Angle).placingNothing()});
  }

  bool turnKey(int key, Qt::KeyboardModifiers modifiers) {
    if (key != Qt::Key_Space || (modifiers & ~Qt::KeypadModifier) != Qt::NoModifier) {
      return false;
    }
    turnQuarter();
    return true;
  }

  void turnQuarter() {
    m_turn += kPi / 2.0;
    qDebug().noquote() << QStringLiteral("Add Symbol turned to %1°").arg(std::lround(angle() * 180.0 / kPi));
  }

  double angle() const { return m_c.fieldValue(QStringLiteral("angle")).value_or(0.0) + m_turn; }

  V2 target(const V2& at) const {
    return V2{m_c.fieldValue(QStringLiteral("x")).value_or(at.x), m_c.fieldValue(QStringLiteral("y")).value_or(at.y)};
  }

  void place(const V2& at) {
    const double turn = angle();
    SketchOp op(m_c);
    QJsonObject cmd = op.command(QStringLiteral("symbol.place"));
    cmd.insert(QStringLiteral("symbol"), m_key);
    cmd.insert(QStringLiteral("at"), xy(at));
    cmd.insert(QStringLiteral("angle"), turn);
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      const QString reason = op.error();
      op.rollback();
      m_c.error(QObject::tr("Could not place the symbol: %1").arg(reason));
      return;
    }
    op.commit();
    qDebug().noquote() << QStringLiteral("Placed symbol %1 in %2 as instance %3 at %4, turned %5°")
                              .arg(m_key, m_c.model().name, result.value(QStringLiteral("instance")).toString(),
                                   text(at))
                              .arg(std::lround(turn * 180.0 / kPi));
    const int leftOut = result.value(QStringLiteral("left_out")).toInt();
    if (leftOut > 0) {
      m_c.notice(QObject::tr("Placed without %n text(s), hatch(es) or attribute(s), which a sketch cannot hold.",
                             nullptr, leftOut));
    }
    // The next one: the typed X and Y are gone, the turn stays.
    m_turn = turn;
    askPlace();
  }

  QString m_key;
  QString m_shown;
  std::vector<std::vector<V2>> m_outline;
  V2 m_at;
  double m_turn = 0.0;
};

// The base point of Export as Symbol: every click gives another one; its
// mark stays where it is while the pointer moves; Enter is the card's OK. Ends
// with the card.
class SymbolBaseTool : public SketchTool {
public:
  SymbolBaseTool(SketchController& controller, QPointF at, std::function<void(QPointF)> picked,
                 std::function<void()> accepted, std::function<void()> ended)
      : SketchTool(controller), m_base{at.x(), at.y()}, m_picked(std::move(picked)),
        m_accepted(std::move(accepted)), m_ended(std::move(ended)) {}
  ~SymbolBaseTool() override {
    if (m_ended) {
      m_ended();
    }
  }
  SymbolBaseTool(const SymbolBaseTool&) = delete;
  SymbolBaseTool& operator=(const SymbolBaseTool&) = delete;

  QString name() const override { return QObject::tr("Export as Symbol"); }
  void start() override {
    m_c.hint(QObject::tr("Export as Symbol: click the point the symbol is placed by, then OK in the card."));
  }
  // It commits nothing: every click is one more point taken, which ends the
  // Object snap menu's action for it (W-996).
  int pointsHeld() const override { return m_clicks; }
  void press(const Snap& snap) override {
    ++m_clicks;
    m_base = snap.at;
    if (m_picked) {
      m_picked(QPointF(m_base.x, m_base.y));
    }
  }
  bool confirm() override {
    if (m_accepted) {
      m_accepted();
    }
    return true; // the card ends it, when it could save
  }
  void paint(ToolPreview& preview) const override { preview.points.push_back(m_base); }

private:
  V2 m_base;
  int m_clicks = 0;
  std::function<void(QPointF)> m_picked;
  std::function<void()> m_accepted;
  std::function<void()> m_ended;
};

} // namespace

void SketchController::addSymbol(const QString& key, const QString& shown) {
  QJsonObject picture;
  try {
    picture = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("symbol_picture")},
                                  {QStringLiteral("symbol"), key},
                                  {QStringLiteral("sketch"), true}});
  } catch (const std::exception& e) {
    error(tr("Could not place the symbol: %1").arg(mitcad::modelMessage(e.what())));
    return;
  }
  if (picture.value(QStringLiteral("outline")).toArray().isEmpty()) {
    error(tr("%1 has only texts, hatches or attributes, which a sketch cannot hold.").arg(shown));
    return;
  }
  startTool(std::make_unique<AddSymbolTool>(*this, key, shown, picture));
}

QStringList SketchController::symbolItems() const {
  QStringList items;
  for (const SelectionItem& item : m_host.selection()) {
    const bool geometry = item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint;
    if (item.owner == m_uid && geometry && !isAxisSelection(item) && !items.contains(item.name)) {
      items << item.name;
    }
  }
  return items;
}

void SketchController::pickSymbolBase(QPointF base, std::function<void(QPointF)> picked,
                                      std::function<void()> accepted, std::function<void()> ended) {
  startTool(std::make_unique<SymbolBaseTool>(*this, base, std::move(picked), std::move(accepted), std::move(ended)));
}

void SketchController::endSymbolBase() {
  if (dynamic_cast<const SymbolBaseTool*>(m_tool.get()) != nullptr) {
    stopTool();
  }
}

QJsonObject SketchController::selectedSymbol() const {
  const BlockInstanceData* instance = selectedInstance();
  if (instance == nullptr || instance->open) {
    return {};
  }
  try {
    return m_host
        .queryObject({{QStringLiteral("query"), QStringLiteral("symbol_origin")},
                      {QStringLiteral("sketch"), m_uid},
                      {QStringLiteral("instances"), QJsonArray{instance->id}}})
        .value(QStringLiteral("placed"))
        .toArray()
        .at(0)
        .toObject();
  } catch (const std::exception&) {
    return {};
  }
}

void SketchController::updateSymbol() {
  const QJsonObject symbol = selectedSymbol();
  if (symbol.isEmpty()) {
    hint(tr("Update from Library: select a symbol placed from a library first."));
    return;
  }
  SketchOp op(*this);
  QJsonObject cmd = op.command(QStringLiteral("symbol.update"));
  cmd.insert(QStringLiteral("instance"), symbol.value(QStringLiteral("instance")));
  QJsonObject result;
  if (!op.run(cmd, &result)) {
    const QString reason = op.error();
    op.rollback();
    error(tr("Could not update the symbol: %1").arg(reason));
    return;
  }
  op.commit();
  const bool updated = result.value(QStringLiteral("updated")).toBool();
  qDebug().noquote() << QStringLiteral("Update from Library in %1: %2")
                            .arg(m_model.name, updated ? QStringLiteral("updated") : QStringLiteral("up to date"));
  if (!updated) {
    // Of its own: no notice before it, and none in front of the next hint.
    m_notice.clear();
    m_noticeLevel = NoticeLevel::Hint;
    m_host.showStatus(tr("The symbol is as its library has it now."), NoticeLevel::Information);
    return;
  }
  const int lost = result.value(QStringLiteral("lost")).toInt();
  if (lost > 0) {
    notice(tr("Updated: %n constraint(s) and dimension(s) went with geometry the symbol no longer has.", nullptr, lost),
           NoticeLevel::Warning);
  } else {
    notice(tr("Updated every one of this symbol in the design's sketches."), NoticeLevel::Information);
  }
}

} // namespace mitcad::sketch
