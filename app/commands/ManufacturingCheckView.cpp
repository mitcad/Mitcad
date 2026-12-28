// SPDX-License-Identifier: MIT
#include "ManufacturingCheckView.hpp"

#include <algorithm>
#include <cstddef>
#include <functional>
#include <utility>
#include <vector>

#include <QComboBox>
#include <QCoreApplication>
#include <QDebug>
#include <QEvent>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QLatin1String>
#include <QMouseEvent>
#include <QPainter>
#include <QPalette>
#include <QPoint>
#include <QRectF>
#include <QSizePolicy>
#include <QStyle>
#include <QStyleOption>
#include <QVBoxLayout>
#include <QWheelEvent>
#include <QtLogging>

#include "../framework/Diagnostics.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/ResultRows.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "ManufacturingCheck.hpp"

namespace mitcad {
namespace {

constexpr int kBadgeSide = 14;
constexpr int kIndent = 18;

QString statusOf(const QJsonObject& component) { return component.value(QStringLiteral("status")).toString(); }

NoticeLevel levelOf(const QString& level) {
  return level == QLatin1String("problem")   ? NoticeLevel::Error
         : level == QLatin1String("warning") ? NoticeLevel::Warning
                                             : NoticeLevel::Information;
}

// A finding's level in a word, for a screen reader.
QString levelWord(const QString& level) {
  return level == QLatin1String("problem")   ? QObject::tr("Problem")
         : level == QLatin1String("warning") ? QObject::tr("Warning")
                                             : QObject::tr("Information");
}

// A label that wraps and asks for no width of its own: the panel's is what
// there is.
QLabel* wrappedLabel(const QString& text) {
  auto* label = new QLabel(text);
  label->setTextFormat(Qt::PlainText);
  label->setWordWrap(true);
  QSizePolicy policy = label->sizePolicy(); // with its height for width
  policy.setHorizontalPolicy(QSizePolicy::Ignored);
  label->setSizePolicy(policy);
  return label;
}

// The level's badge, as notices show it.
class LevelBadge : public QWidget {
public:
  explicit LevelBadge(NoticeLevel level) : m_level(level) {
    setFixedSize(kBadgeSide, kBadgeSide);
    setAttribute(Qt::WA_TransparentForMouseEvents);
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    paintNoticeBadge(painter, QRectF(1.0, 1.0, kBadgeSide - 2.0, kBadgeSide - 2.0), m_level, QColor(Qt::transparent));
  }

private:
  NoticeLevel m_level;
};

// The folding arrow of a kind's row, the style's own.
class FoldArrow : public QWidget {
public:
  explicit FoldArrow(bool open) : m_open(open) {
    setFixedSize(kBadgeSide, kBadgeSide);
    setAttribute(Qt::WA_TransparentForMouseEvents);
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    QStyleOption option;
    option.initFrom(this);
    option.rect = rect().adjusted(2, 2, -2, -2);
    style()->drawPrimitive(m_open ? QStyle::PE_IndicatorArrowDown : QStyle::PE_IndicatorArrowRight, &option, &painter,
                           this);
  }

private:
  bool m_open;
};

// A row of the list: its fill while the pointer or the keyboard is on it,
// and what a click, Space or Enter does.
class CheckRow : public QWidget {
public:
  CheckRow(std::function<void(bool)> pointed, std::function<void()> activated)
      : m_pointed(std::move(pointed)), m_activated(std::move(activated)) {
    // By Tab, not by a click: the keyboard stays where the user types.
    setFocusPolicy(Qt::TabFocus);
    setMouseTracking(true);
    setCursor(Qt::PointingHandCursor);
  }

protected:
  bool event(QEvent* event) override {
    switch (event->type()) {
    case QEvent::Enter:
    case QEvent::MouseMove:
      setOver(true);
      break;
    case QEvent::Leave:
    case QEvent::Hide:
      setOver(false);
      break;
    case QEvent::FocusIn:
    case QEvent::FocusOut:
      update();
      say();
      break;
    case QEvent::MouseButtonPress:
      if (static_cast<QMouseEvent*>(event)->button() == Qt::LeftButton) {
        event->accept(); // its release comes here
        return true;
      }
      break;
    case QEvent::MouseButtonRelease: {
      const auto* mouse = static_cast<QMouseEvent*>(event);
      if (mouse->button() == Qt::LeftButton && rect().contains(mouse->position().toPoint())) {
        activate();
        return true;
      }
      break;
    }
    case QEvent::ShortcutOverride: // not the panel's OK
    case QEvent::KeyPress: {
      const auto* key = static_cast<QKeyEvent*>(event);
      if (key->modifiers().testFlag(Qt::ControlModifier) ||
          (key->key() != Qt::Key_Space && key->key() != Qt::Key_Return && key->key() != Qt::Key_Enter)) {
        break;
      }
      event->accept();
      if (event->type() == QEvent::KeyPress && !key->isAutoRepeat()) {
        activate();
      }
      return true;
    }
    default:
      break;
    }
    return QWidget::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    if (!m_over && !hasFocus()) {
      return;
    }
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(hasFocus() ? QPen(accentColor(), 1.0) : QPen(Qt::NoPen));
    painter.setBrush(themeColor(ColorRole::HoverFill, QGuiApplication::palette()));
    painter.drawRoundedRect(QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5), 4.0, 4.0);
  }

private:
  void setOver(bool over) {
    if (over != m_over) {
      m_over = over;
      update();
      say();
    }
  }
  void say() {
    const bool pointed = m_over || hasFocus();
    if (pointed != m_said) {
      m_said = pointed;
      if (m_pointed) {
        m_pointed(pointed);
      }
    }
  }
  void activate() {
    if (m_activated) {
      const std::function<void()> activated = m_activated; // the row may go with it
      activated();
    }
  }

  std::function<void(bool)> m_pointed;
  std::function<void()> m_activated;
  bool m_over = false;
  bool m_said = false;
};

// The wheel over a closed drop-down goes on to the panel, as over the
// panel's own (CommandPanel::eventFilter, mitcad#3593).
class MethodBox : public QComboBox {
protected:
  void wheelEvent(QWheelEvent* event) override {
    static const bool wheelChooses = qEnvironmentVariableIntValue("MITCAD_TEST_WHEEL_CHOOSES") == 1;
    if (wheelChooses) {
      QComboBox::wheelEvent(event);
    } else {
      event->ignore();
    }
  }
};

QString at(const QWidget* widget) {
  const QPoint host = GlassCard::mapToHost(widget, widget->rect().center());
  return QStringLiteral("%1,%2").arg(host.x()).arg(host.y());
}

// The name a row's place is logged under, as the log has it: without the
// marks round the component's name (mcp/LogNames.hpp), so that the UI
// tests' driver finds the row by the logged line and scrolls it into view.
void setLoggedPlace(QWidget* row, const QString& place) {
  row->setProperty(kResultPlaceProperty, logname::unmarked(place).text);
}

// A component's method as the log has it.
QString methodLog(const QJsonObject& component) {
  const QString method = component.value(QStringLiteral("method")).toString();
  if (method.isEmpty()) {
    return QStringLiteral("no method");
  }
  return component.value(QStringLiteral("method_from")).toString() == QLatin1String("automatic")
             ? method + QStringLiteral(" (automatic)")
             : method;
}

} // namespace

ManufacturingCheckView::ManufacturingCheckView(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("manufacturingCheck"));
  setAccessibleName(tr("Components"));
  m_column = new QVBoxLayout(this);
  m_column->setContentsMargins(0, 0, 0, 0);
  m_column->setSpacing(12);
  hide(); // until there is an answer
}

void ManufacturingCheckView::setAnswer(const QJsonObject& answer) {
  m_answer = answer;
  const QJsonArray components = answer.value(QStringLiteral("components")).toArray();
  std::vector<Block> blocks;
  blocks.reserve(static_cast<std::size_t>(components.size()));
  bool moved = static_cast<std::size_t>(components.size()) != m_blocks.size();
  bool working = false;
  for (qsizetype i = 0; i < components.size(); ++i) {
    const QJsonObject component = components.at(i).toObject();
    const QString uid = component.value(QStringLiteral("component")).toString();
    const QString status = statusOf(component);
    working = working || status == QLatin1String("waiting") || status == QLatin1String("checking");
    const auto known =
        std::find_if(m_blocks.begin(), m_blocks.end(), [&uid](const Block& block) { return block.component == uid; });
    Block block;
    if (known != m_blocks.end()) {
      moved = moved || known - m_blocks.begin() != i;
      block = std::move(*known);
      known->box = nullptr; // taken
      known->component.clear();
    } else {
      moved = true;
      block.component = uid;
    }
    if (block.box == nullptr || block.shown != component) {
      if (block.box != nullptr) {
        m_column->removeWidget(block.box);
        block.box->hide();
        block.box->deleteLater(); // a drop-down of it may be open
      }
      build(block, component);
      m_column->insertWidget(static_cast<int>(i), block.box);
    }
    blocks.push_back(std::move(block));
  }
  for (const Block& gone : m_blocks) {
    if (gone.box != nullptr) {
      m_column->removeWidget(gone.box);
      gone.box->hide();
      gone.box->deleteLater();
    }
  }
  m_blocks = std::move(blocks);
  if (moved) {
    for (const Block& block : m_blocks) {
      m_column->removeWidget(block.box);
    }
    for (const Block& block : m_blocks) {
      m_column->addWidget(block.box);
    }
  }
  // While the model computes the design does not change: a method is
  // chosen once the check has ended or was canceled.
  for (const Block& block : m_blocks) {
    block.method->setEnabled(!working);
  }
  setVisible(!m_blocks.empty());
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void ManufacturingCheckView::showAgain() {
  for (Block& block : m_blocks) {
    block.shown = QJsonObject();
  }
  const QJsonObject answer = m_answer;
  setAnswer(answer);
}

void ManufacturingCheckView::build(Block& block, const QJsonObject& component) {
  block.shown = component;
  block.rows.clear();
  const QString name = component.value(QStringLiteral("name")).toString();
  const QString loggedName = logname::component(name);
  auto* box = new QWidget(this);
  box->setObjectName(QStringLiteral("manufacturingComponent_") + block.component);
  // No minimum width of its own: a wrapped text's height is the one at the
  // panel's width (ResultRows' followColumnWidth, mitcad#2956).
  box->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
  auto* column = new QVBoxLayout(box);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(4);
  auto* title = wrappedLabel(name);
  QFont font = title->font();
  font.setWeight(QFont::DemiBold);
  title->setFont(font);
  column->addWidget(title);

  auto* method = new MethodBox;
  method->setObjectName(QStringLiteral("manufacturingMethod_") + block.component);
  method->setAccessibleName(tr("Manufacturing Method of %1").arg(name));
  method->setToolTip(tr("How the component is made; kept as its Manufacturing Method property"));
  method->setFocusPolicy(Qt::TabFocus);
  method->setMinimumContentsLength(8);
  method->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  const QStringList& methods = manufacturingMethods();
  for (const QString& one : methods) {
    method->addItem(one == methods.first() ? manufacturingAutomaticLabel(component) : manufacturingMethodLabel(one), one);
  }
  const bool chosen = component.value(QStringLiteral("method_from")).toString() == QLatin1String("chosen");
  method->setCurrentIndex(
      chosen ? std::max(0, method->findData(component.value(QStringLiteral("method")).toString())) : 0);
  connect(method, &QComboBox::activated, this, [this, method, uid = block.component, loggedName](int index) {
    const QString value = method->itemData(index).toString();
    qDebug().noquote() << QStringLiteral("Manufacturing method of %1 chosen: %2").arg(loggedName, value);
    if (m_actions.methodChosen) {
      m_actions.methodChosen(uid, value);
    }
  });
  column->addWidget(method);
  block.method = method;

  // The result in words, with its worst finding's icon and colour.
  const int problems = component.value(QStringLiteral("problems")).toInt();
  const int warnings = component.value(QStringLiteral("warnings")).toInt();
  const QString status = statusOf(component);
  auto* line = new QHBoxLayout;
  line->setSpacing(4);
  auto* result = wrappedLabel(manufacturingResult(component));
  result->setObjectName(QStringLiteral("manufacturingResult_") + block.component);
  const auto badge = [line](NoticeLevel level) { line->addWidget(new LevelBadge(level), 0, Qt::AlignTop); };
  if (problems > 0 || status == QLatin1String("failed")) {
    badge(NoticeLevel::Error);
    setErrorStyleSheet(result);
  } else if (warnings > 0 || status == QLatin1String("choose_method")) {
    badge(NoticeLevel::Warning);
    setWarningStyleSheet(result);
  } else if (status == QLatin1String("no_problems")) {
    badge(NoticeLevel::Success);
    setRoleStyleSheet(result, ColorRole::SuccessText);
  } else {
    setRoleStyleSheet(result, quietTextRole());
  }
  line->addWidget(result, 1);
  column->addLayout(line);

  const QJsonArray notes = component.value(QStringLiteral("notes")).toArray();
  for (const QJsonValue& note : notes) {
    auto* label = wrappedLabel(modelMessage(note.toString()));
    setRoleStyleSheet(label, quietTextRole());
    column->addWidget(label);
  }

  qDebug().noquote() << QStringLiteral("Manufacturing component %1: %2: %3")
                            .arg(loggedName, methodLog(component), manufacturingResultLog(component));
  for (const ManufacturingKind& kind : manufacturingKinds(component)) {
    const QString place = QStringLiteral("%1/%2").arg(loggedName, kind.kind);
    qDebug().noquote() << QStringLiteral("Manufacturing findings %1: %2: %3")
                              .arg(place, kind.level)
                              .arg(static_cast<int>(kind.findings.size()));
    if (kind.findings.size() == 1) {
      addFinding(block, *column, place + QStringLiteral("/1"), kind.findings.front(), 0);
      continue;
    }
    // Several of a kind: one row with their number, which opens to them.
    const QString key = QStringLiteral("%1/%2/%3").arg(block.component, kind.kind, kind.level);
    const bool open = m_open.contains(key);
    QJsonArray all;
    for (const QJsonObject& finding : kind.findings) {
      for (const QJsonValue& of : manufacturingPlaces(finding)) {
        all.append(of);
      }
    }
    const QString text = tr("%1 (%2)").arg(kind.title).arg(static_cast<int>(kind.findings.size()));
    auto* row = new CheckRow(
        [this, all](bool pointed) {
          if (m_actions.hovered) {
            m_actions.hovered(pointed ? all : QJsonArray());
          }
        },
        [this, key, place, uid = block.component] {
          const bool opened = !m_open.contains(key);
          if (opened) {
            m_open.insert(key);
          } else {
            m_open.remove(key);
          }
          qDebug().noquote() << QStringLiteral("Manufacturing kind %1 %2")
                                    .arg(place, opened ? QStringLiteral("opened") : QStringLiteral("folded"));
          // Built again once this row's event is over.
          TestSync::singleShot(0, this, [this, uid] {
            for (Block& of : m_blocks) {
              if (of.component == uid) {
                of.shown = QJsonObject();
              }
            }
            setAnswer(QJsonObject(m_answer));
          });
        });
    row->setObjectName(QStringLiteral("manufacturingKind"));
    row->setAccessibleName(tr("%1: %2").arg(levelWord(kind.level), text));
    row->setAccessibleDescription(open ? tr("Hides the single findings") : tr("Shows the single findings"));
    setLoggedPlace(row, QStringLiteral("Manufacturing kind %1").arg(place));
    auto* cells = new QHBoxLayout(row);
    cells->setContentsMargins(4, 2, 4, 2);
    cells->setSpacing(4);
    cells->addWidget(new FoldArrow(open), 0, Qt::AlignTop);
    cells->addWidget(new LevelBadge(levelOf(kind.level)), 0, Qt::AlignTop);
    auto* label = wrappedLabel(text);
    label->setAttribute(Qt::WA_TransparentForMouseEvents);
    cells->addWidget(label, 1);
    column->addWidget(row);
    Row logged;
    logged.place = QStringLiteral("Manufacturing kind %1").arg(place);
    logged.widget = row;
    logged.kind = true;
    logged.open = open;
    block.rows.push_back(logged);
    if (open) {
      int number = 0;
      for (const QJsonObject& finding : kind.findings) {
        addFinding(block, *column, QStringLiteral("%1/%2").arg(place).arg(++number), finding, kIndent);
      }
    }
  }
  block.box = box;
}

void ManufacturingCheckView::addFinding(Block& block, QVBoxLayout& column, const QString& place,
                                        const QJsonObject& finding, int indent) {
  const QString text = manufacturingMessage(finding);
  const QString level = finding.value(QStringLiteral("level")).toString();
  auto* row = new CheckRow(
      [this, places = manufacturingPlaces(finding)](bool pointed) {
        if (m_actions.hovered) {
          m_actions.hovered(pointed ? places : QJsonArray());
        }
      },
      [this, finding, place] {
        qDebug().noquote() << QStringLiteral("Manufacturing finding %1 clicked").arg(place);
        if (m_actions.clicked) {
          m_actions.clicked(finding);
        }
      });
  row->setObjectName(QStringLiteral("manufacturingFinding"));
  row->setAccessibleName(tr("%1: %2").arg(levelWord(level), text));
  row->setAccessibleDescription(tr("Zooms to it"));
  setLoggedPlace(row, QStringLiteral("Manufacturing finding %1").arg(place));
  auto* cells = new QHBoxLayout(row);
  cells->setContentsMargins(4 + indent, 2, 4, 2);
  cells->setSpacing(4);
  cells->addWidget(new LevelBadge(levelOf(level)), 0, Qt::AlignTop);
  auto* label = wrappedLabel(text);
  label->setAttribute(Qt::WA_TransparentForMouseEvents);
  cells->addWidget(label, 1);
  column.addWidget(row);
  Row logged;
  logged.place = QStringLiteral("Manufacturing finding %1").arg(place);
  logged.widget = row;
  block.rows.push_back(logged);
}

QStringList ManufacturingCheckView::places() const {
  QStringList lines;
  if (!isVisible()) {
    return lines;
  }
  for (const Block& block : m_blocks) {
    const QString name = logname::component(block.shown.value(QStringLiteral("name")).toString());
    lines << QStringLiteral("Manufacturing method %1 at %2%3")
                 .arg(name, at(block.method), block.method->isEnabled() ? QString() : QStringLiteral(" (disabled)"));
    for (const Row& row : block.rows) {
      lines << QStringLiteral("%1 at %2%3")
                   .arg(row.place, at(row.widget), row.kind && !row.open ? QStringLiteral(" (folded)") : QString());
    }
  }
  return lines;
}

void ManufacturingCheckView::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
  const QStringList lines = places();
  if (lines.isEmpty() || lines == m_logged) {
    return;
  }
  m_logged = lines;
  for (const QString& line : lines) {
    qDebug().noquote() << line;
  }
}

} // namespace mitcad
