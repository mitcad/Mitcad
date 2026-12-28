// SPDX-License-Identifier: MIT
#include "ConfigurationBar.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <exception>

#include <QComboBox>
#include <QFontMetrics>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QSignalBlocker>
#include <QSlider>
#include <QtLogging>

#include "../forms/FormData.hpp"
#include "../forms/ParameterForm.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "DocumentHost.hpp"

namespace mitcad {
namespace {

namespace cfg = configurations;

constexpr int kMaxSteps = 10000; // a slider's positions at the most

} // namespace

ConfigurationBar::ConfigurationBar(DocumentHost& host, QWidget* parent) : QWidget(parent), m_host(host) {
  setObjectName(QStringLiteral("configurationBar"));
  setProperty("nativeCompactPanel", true);
  setProperty("nativeLayoutContract", true);
  m_grid = new QGridLayout(this);
  m_grid->setContentsMargins(6, 4, 6, 6);
  m_grid->setColumnStretch(1, 1);
  // The design's form (mitcad#2691) on the first line: shown instead of the
  // rows' chooser and the choosers of the options it has (refresh).
  m_form = new ParameterForm([this](const QJsonObject& command) { runForm(command); }, this);
  m_form->setObjectName(QStringLiteral("configurationForm"));
  m_form->setCompact(true);
  m_form->setLogName(QStringLiteral("Configuration form"));
  m_form->hide();
  m_grid->addWidget(m_form, 0, 0, 1, 2);
  m_title = new QLabel(tr("Configuration"));
  QFont font = m_title->font();
  font.setBold(true);
  m_title->setFont(font);
  m_title->setObjectName(QStringLiteral("configurationRowLabel"));
  m_row = new QComboBox;
  m_row->setObjectName(QStringLiteral("configurationRow"));
  m_row->setFocusPolicy(Qt::StrongFocus);
  m_row->hide();
  m_grid->addWidget(m_title, 1, 0);
  m_grid->addWidget(m_row, 1, 1);
  // A closed table whose options choose the row: that row under the
  // choosers (showRows).
  m_shownRow = new QLabel;
  m_shownRow->setObjectName(QStringLiteral("configurationShownRow"));
  m_shownRow->setWordWrap(true);
  m_shownRow->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_shownRow->hide();
  m_grid->addWidget(m_shownRow, 2, 0, 1, 2);
  m_notice = new QLabel;
  m_notice->setObjectName(QStringLiteral("configurationNotice"));
  m_notice->setWordWrap(true);
  m_notice->hide();
  m_grid->addWidget(m_notice, 3, 0, 1, 2);
  connect(m_row, &QComboBox::activated, this, [this](int index) {
    const QString row = m_row->itemData(index).toString();
    if (!row.isEmpty()) {
      chooseRow(row);
    }
  });
  new PlaceWatcher(this, [this] { logLayout(); });
  hide();
}

void ConfigurationBar::refresh() {
  m_table = cfg::Table();
  m_report = cfg::Report();
  try {
    m_table = cfg::readTable(m_host.model().queryObject(cfg::configurationsQuery()));
    if (!m_table.options.isEmpty()) {
      m_report = cfg::readReport(m_host.model().queryObject(cfg::configureQuery()));
    }
  } catch (const std::exception&) {
    // A table the model cannot report on: the window says why; the bar
    // offers nothing.
    m_table = cfg::Table();
    m_report = cfg::Report();
  }
  const bool shown = !m_report.options.isEmpty() || !m_table.rows.isEmpty();
  if (isHidden() == shown) {
    setVisible(shown);
  }
  if (m_present != shown) {
    m_present = shown;
    emit presenceChanged(shown);
  }
  // The design's form, when it has one: the panel shows it in place of the
  // Published Parameters card, its fields in place of their options'
  // choosers (docs/ui-conventions.md, Configurations; the owner, 29
  // November 2026).
  QJsonObject formAnswer;
  if (shown) {
    try {
      formAnswer = m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("form")}});
    } catch (const std::exception&) {
      formAnswer = QJsonObject();
    }
  }
  const bool withForm = shown && !forms::readForm(formAnswer).isEmpty();
  if (withForm) {
    m_form->setPictureFolder(m_host.documentFolder());
    m_form->setForm(formAnswer);
  }
  m_form->setVisible(withForm);
  if (m_withForm != withForm) {
    m_withForm = withForm;
    qDebug().noquote() << QStringLiteral("Configuration bar form: %1")
                              .arg(withForm ? QStringLiteral("shown") : QStringLiteral("none"));
    emit formShownChanged(withForm);
  }
  if (!shown) {
    if (m_loggedState != QStringLiteral("none")) {
      m_loggedState = QStringLiteral("none");
      qDebug().noquote() << "Configuration bar: none";
    }
    return;
  }
  // The widgets are made again only when the choices change (another
  // option, another list of allowed values, a range with or without a
  // slider, an option on the form or not); otherwise the values are shown
  // in them.
  QStringList structure;
  if (m_withForm) {
    structure << QStringLiteral("form");
  }
  for (const cfg::Row& row : std::as_const(m_table.rows)) {
    structure << row.name;
  }
  for (const cfg::OptionReport& option : std::as_const(m_report.options)) {
    if (onForm(option.name)) {
      structure << QStringLiteral("%1|form").arg(option.name);
      continue;
    }
    structure << QStringLiteral("%1|%2|%3|%4|%5")
                     .arg(option.name, option.text ? QStringLiteral("text") : QStringLiteral("number"))
                     .arg(option.driven ? 1 : 0)
                     .arg(static_cast<int>(option.allowed.kind))
                     .arg(option.allowed.kind == cfg::Domain::Kind::List
                              ? option.allowed.summary()
                              : QString::number(option.allowed.hasSlider() ? 1 : 0));
  }
  const QString key = structure.join(QLatin1Char('\n'));
  if (key != m_structure) {
    m_structure = key;
    rebuild();
  }
  showValues();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

void ConfigurationBar::setHeaderTitled(bool titled) {
  m_titled = titled;
  QFont font = m_title->font();
  font.setBold(!titled);
  m_title->setFont(font);
  showRows();
}

void ConfigurationBar::showRows() {
  // The rows' way (docs/ui-conventions.md, Configurations; the owner, 29
  // November 2026): an open table's presets and a closed table's rows
  // chosen by name in the chooser, the row a closed table's options chose
  // shown under them; nothing without rows.
  const forms::RowChoice choice = forms::rowChoice(!m_table.rows.isEmpty(), m_table.closed, m_report.rowsByOptions);
  // The form shows the rows itself, as it shows them everywhere.
  const bool chooser = !m_withForm && (choice == forms::RowChoice::Preset || choice == forms::RowChoice::Row);
  m_row->setVisible(chooser);
  if (chooser) {
    m_row->setToolTip(forms::rowChooserTip(choice));
    m_row->setAccessibleName(forms::rowChooserLabel(choice));
  }
  // In a panel titled Configuration the chooser's label names what it
  // chooses; the bar alone has its own bold title.
  m_title->setText(m_titled ? forms::rowChooserLabel(choice) : tr("Configuration"));
  m_title->setVisible(!m_titled || chooser);
  const cfg::Row* chosen =
      !m_withForm && choice == forms::RowChoice::Shown ? m_table.row(m_report.row) : nullptr;
  if (chosen != nullptr) {
    m_shownRow->setText(forms::shownRow(chosen->name, chosen->designation));
    m_shownRow->setToolTip(forms::shownRowTip(chosen->name));
    m_shownRow->setAccessibleName(m_shownRow->text());
  } else {
    m_shownRow->clear();
  }
  m_shownRow->setVisible(chosen != nullptr);
  if (m_title->isVisibleTo(this) && m_title->text() != m_loggedLabel) {
    m_loggedLabel = m_title->text();
    qDebug().noquote() << QStringLiteral("Configuration bar row label: %1").arg(m_loggedLabel);
  }
  const QString rows = QStringLiteral("%1%2").arg(forms::rowChoiceName(choice),
                                                  chosen != nullptr ? QStringLiteral(" ") + m_shownRow->text()
                                                                    : QString());
  if (rows != m_loggedRows) {
    m_loggedRows = rows;
    qDebug().noquote() << QStringLiteral("Configuration bar rows: %1").arg(rows);
  }
}

void ConfigurationBar::rebuild() {
  for (QWidget* widget : std::as_const(m_owned)) {
    m_grid->removeWidget(widget);
    widget->hide();
    widget->deleteLater();
  }
  m_owned.clear();
  m_choosers.clear();
  m_grid->removeWidget(m_shownRow);
  m_grid->removeWidget(m_notice);
  int line = 2;
  for (const cfg::OptionReport& option : std::as_const(m_report.options)) {
    const QString name = option.name;
    if (onForm(name)) {
      continue; // the form's field chooses it
    }
    auto* label = new QLabel(name, this);
    m_owned << label;
    m_grid->addWidget(label, line, 0);
    Chooser chooser;
    chooser.option = name;
    if (option.driven) {
      chooser.label = new QLabel(this);
      chooser.label->setObjectName(QStringLiteral("configurationDriven_%1").arg(name));
      m_owned << chooser.label;
      m_grid->addWidget(chooser.label, line, 1);
    } else if (option.allowed.kind == cfg::Domain::Kind::List) {
      auto* combo = new QComboBox(this);
      combo->setObjectName(QStringLiteral("configurationChooser_%1").arg(name));
      combo->setFocusPolicy(Qt::StrongFocus);
      for (const cfg::DomainValue& value : option.allowed.values) {
        combo->addItem(value.text, cfg::chooserValue(option, value).toVariant());
      }
      connect(combo, &QComboBox::activated, this, [this, name, combo](int index) {
        const QVariant data = combo->itemData(index);
        if (data.isValid()) {
          choose(name, QJsonValue::fromVariant(data), combo->itemText(index));
        }
      });
      chooser.combo = combo;
      m_owned << combo;
      m_grid->addWidget(combo, line, 1);
    } else {
      auto* holder = new QWidget(this);
      auto* row = new QHBoxLayout(holder);
      row->setContentsMargins(0, 0, 0, 0);
      auto* field = new QLineEdit(holder);
      field->setObjectName(QStringLiteral("configurationField_%1").arg(name));
      // Wide enough for the range's ends and the value as shown (`1200 mm`),
      // so the slider beside it cannot squeeze a value out of sight
      // (mitcad#969).
      const QStringList shownTexts{option.allowed.minText, option.allowed.maxText, option.valueText};
      int widestText = 0;
      for (const QString& shown : std::as_const(shownTexts)) {
        widestText = std::max(widestText, field->fontMetrics().horizontalAdvance(shown));
      }
      const int fieldWidth = widestText + 16; // the frame and the text margins
      field->setMinimumWidth(fieldWidth);
      row->addWidget(field, 1);
      connect(field, &QLineEdit::editingFinished, this, [this, name, field] {
        if (!field->isModified()) {
          return; // the focus left without an edit
        }
        field->setModified(false);
        if (const cfg::OptionReport* report = m_report.option(name)) {
          choose(name, cfg::chooserValue(*report, field->text()), field->text().trimmed());
        }
      });
      chooser.field = field;
      if (option.allowed.hasSlider()) {
        const double span = *option.allowed.max - *option.allowed.min;
        const double steps =
            option.allowed.step && *option.allowed.step > 0 ? std::floor(span / *option.allowed.step + 1e-9) : 100.0;
        chooser.steps = static_cast<int>(std::clamp(steps, 1.0, static_cast<double>(kMaxSteps)));
        auto* slider = new QSlider(Qt::Horizontal, holder);
        slider->setObjectName(QStringLiteral("configurationSlider_%1").arg(name));
        slider->setProperty("nativeSliderOnRelease", true);
        slider->setRange(0, chooser.steps);
        slider->setFocusPolicy(Qt::StrongFocus);
        field->setMaximumWidth(std::max(96, fieldWidth));
        row->addWidget(slider, 2);
        chooser.slider = slider;
        const int positions = chooser.steps;
        // The value in mm or rad, as `configure` takes a number.
        const auto send = [this, name, slider, positions] {
          Chooser at;
          at.option = name;
          at.steps = positions;
          const double value = sliderValue(at, slider->value());
          choose(name, value, QString::number(value, 'g', 12));
        };
        // A drag sets the value when it is let go; the keys and a click on
        // the groove at once.
        connect(slider, &QSlider::sliderReleased, this, send);
        connect(slider, &QSlider::valueChanged, this, [slider, send] {
          if (!slider->isSliderDown()) {
            send();
          }
        });
      }
      m_owned << holder;
      m_grid->addWidget(holder, line, 1);
    }
    m_choosers << chooser;
    ++line;
  }
  m_grid->addWidget(m_shownRow, line, 0, 1, 2);
  m_grid->addWidget(m_notice, line + 1, 0, 1, 2);
}

void ConfigurationBar::showValues() {
  {
    const QSignalBlocker blocker(m_row);
    m_row->clear();
    if (m_report.row.isEmpty() || m_table.row(m_report.row) == nullptr) {
      // A combination of no row: Custom for an open table's presets.
      m_row->addItem(forms::noRowText(forms::rowChoice(true, m_table.closed, false)), QString());
    }
    for (const cfg::Row& row : std::as_const(m_table.rows)) {
      m_row->addItem(row.name, row.name);
    }
    m_row->setCurrentIndex(std::max(0, m_row->findData(m_report.row)));
  }
  showRows();
  QStringList state;
  for (Chooser& chooser : m_choosers) {
    const cfg::OptionReport* option = m_report.option(chooser.option);
    if (option == nullptr) {
      continue;
    }
    QString why = tr("Allowed values: %1").arg(option->allowed.summary());
    if (!option->restrictedBy.isEmpty()) {
      why += QLatin1Char('\n') + tr("Restricted by %1").arg(option->restrictedBy.join(QStringLiteral(", ")));
    }
    if (chooser.label != nullptr) {
      // By Formula: the evaluated value, the expression in its tooltip.
      chooser.label->setText(option->valueText);
      chooser.label->setToolTip(tr("By formula: %1").arg(option->expression));
    }
    if (chooser.combo != nullptr) {
      const QSignalBlocker blocker(chooser.combo);
      for (int i = chooser.combo->count() - 1; i >= 0; --i) {
        if (!chooser.combo->itemData(i).isValid()) {
          chooser.combo->removeItem(i);
        }
      }
      int index = chooser.combo->findText(option->valueText);
      if (index < 0) {
        // A value that is not an allowed value now (a broken rule, a By
        // Formula option before it): shown, not offered.
        chooser.combo->insertItem(0, option->valueText, QVariant());
        index = 0;
      }
      chooser.combo->setCurrentIndex(index);
      chooser.combo->setToolTip(why);
    }
    if (chooser.field != nullptr) {
      chooser.field->setText(option->valueText);
      if (!chooser.field->hasFocus()) {
        // Shown from its start: a value wider than the field keeps its
        // first digits in sight, not only its unit (mitcad#969).
        chooser.field->setCursorPosition(0);
      }
      chooser.field->setToolTip(why);
    }
    if (chooser.slider != nullptr) {
      const QSignalBlocker blocker(chooser.slider);
      chooser.slider->setValue(sliderPosition(chooser, option->value.toDouble()));
      chooser.slider->setToolTip(why);
    }
    state << QStringLiteral("%1 = %2 (%3)")
                 .arg(option->name, option->valueText,
                      option->driven ? QStringLiteral("driven")
                      : option->allowed.kind == cfg::Domain::Kind::List
                          ? option->allowed.summary().replace(QStringLiteral(", "), QStringLiteral(" | "))
                          : option->allowed.summary());
  }
  const QString logged = QStringLiteral("%1; row %2")
                             .arg(state.join(QStringLiteral("; ")),
                                  m_report.row.isEmpty() ? QStringLiteral("none") : m_report.row);
  if (logged != m_loggedState) {
    m_loggedState = logged;
    qDebug().noquote() << QStringLiteral("Configuration bar: %1").arg(logged);
  }
}

double ConfigurationBar::sliderValue(const Chooser& chooser, int position) const {
  const cfg::OptionReport* option = m_report.option(chooser.option);
  if (option == nullptr || !option->allowed.hasSlider() || chooser.steps <= 0) {
    return 0.0;
  }
  const cfg::Domain& allowed = option->allowed;
  if (allowed.step && *allowed.step > 0) {
    return std::min(*allowed.max, *allowed.min + position * *allowed.step);
  }
  return *allowed.min + (*allowed.max - *allowed.min) * position / chooser.steps;
}

int ConfigurationBar::sliderPosition(const Chooser& chooser, double value) const {
  const cfg::OptionReport* option = m_report.option(chooser.option);
  if (option == nullptr || !option->allowed.hasSlider() || chooser.steps <= 0) {
    return 0;
  }
  const cfg::Domain& allowed = option->allowed;
  const double unit = allowed.step && *allowed.step > 0 ? *allowed.step
                                                        : (*allowed.max - *allowed.min) / chooser.steps;
  const long position = std::lround((value - *allowed.min) / unit);
  return static_cast<int>(std::clamp(position, 0L, static_cast<long>(chooser.steps)));
}

void ConfigurationBar::choose(const QString& option, const QJsonValue& value, const QString& shown) {
  qDebug().noquote() << QStringLiteral("Configuration chosen: %1 = %2").arg(option, shown);
  run(cfg::configureCommand({{option, value}}), QStringLiteral("%1 = %2").arg(option, shown));
}

void ConfigurationBar::chooseRow(const QString& row) {
  qDebug().noquote() << QStringLiteral("Configuration row chosen: %1").arg(row);
  run(cfg::applyCommand(row), row);
}

void ConfigurationBar::run(const QJsonObject& command, const QString& what) {
  // After the chooser's own handling: the command refreshes the bar, which
  // may make the chooser again.
  TestSync::singleShot(0, this, [this, command, what] {
    const auto go = [this, command, what] {
      QString blocked = m_host.readOnlyReason();
      if (blocked.isEmpty() && !m_host.canChangeModel()) {
        blocked = m_host.changeBlockedReason();
      }
      if (!blocked.isEmpty()) {
        showNotice(blocked, true);
        qDebug().noquote() << QStringLiteral("Configuration refused: %1").arg(logname::text(blocked));
        refresh();
        return;
      }
      QJsonObject result;
      if (m_host.runModelCommand(command, &result)) {
        if (const std::optional<cfg::Refusal> refused = cfg::readRefusal(result.value(QStringLiteral("refused")))) {
          const QString text = tr("%1 is refused: %2").arg(what, refused->describe());
          showNotice(text, true);
          m_host.showStatus(text, NoticeLevel::Error);
          qDebug().noquote() << QStringLiteral("Configuration refused: %1").arg(logname::text(refused->describe()));
        } else {
          const QString notice = cfg::movesNotice(cfg::readMoves(result.value(QStringLiteral("moves"))));
          showNotice(notice, false);
          if (!notice.isEmpty()) {
            m_host.showStatus(notice, NoticeLevel::Information);
            qDebug().noquote() << QStringLiteral("Configuration moves: %1").arg(logname::text(notice));
          }
        }
      } else if (!m_host.lastCancelled()) {
        showNotice(mitcad::modelMessage(m_host.lastError()), true);
        qDebug().noquote() << QStringLiteral("Configuration refused: %1").arg(logname::text(m_host.lastError()));
      }
      refresh();
    };
    if (m_host.modelBusy()) {
      m_host.whenIdle(this, go);
    } else {
      go();
    }
  });
}

bool ConfigurationBar::onForm(const QString& option) const {
  return m_withForm && m_form->form().field(option) != nullptr;
}

void ConfigurationBar::runForm(const QJsonObject& command) {
  // After the form's own handling: the command refreshes the bar and the
  // form.
  TestSync::singleShot(0, this, [this, command] {
    const auto go = [this, command] {
      QString blocked = m_host.readOnlyReason();
      if (blocked.isEmpty() && !m_host.canChangeModel()) {
        blocked = m_host.changeBlockedReason();
      }
      if (!blocked.isEmpty()) {
        qDebug().noquote() << QStringLiteral("Configuration refused: %1").arg(logname::text(blocked));
        refresh();
        m_form->showRefusal(blocked);
        return;
      }
      QJsonObject result;
      if (m_host.runModelCommand(command, &result)) {
        refresh();
        m_form->showResult(result);
        if (const std::optional<cfg::Refusal> refused = cfg::readRefusal(result.value(QStringLiteral("refused")))) {
          qDebug().noquote() << QStringLiteral("Configuration refused: %1").arg(logname::text(refused->describe()));
        } else if (const QString notice = cfg::movesNotice(cfg::readMoves(result.value(QStringLiteral("moves"))));
                   !notice.isEmpty()) {
          m_host.showStatus(notice, NoticeLevel::Information);
          qDebug().noquote() << QStringLiteral("Configuration moves: %1").arg(logname::text(notice));
        }
      } else if (m_host.lastCancelled()) {
        refresh();
      } else {
        const QString problem = mitcad::modelMessage(m_host.lastError());
        qDebug().noquote() << QStringLiteral("Configuration refused: %1").arg(logname::text(m_host.lastError()));
        refresh();
        m_form->showRefusal(problem);
      }
    };
    if (m_host.modelBusy()) {
      m_host.whenIdle(this, go);
    } else {
      go();
    }
  });
}

void ConfigurationBar::showNotice(const QString& text, bool error) {
  m_notice->setText(text);
  if (error) {
    setErrorStyleSheet(m_notice);
  } else {
    // Automatic adjustments are information, not a warning (mitcad#1040):
    // the plain text colour.
    setErrorStyleSheet(m_notice, QString());
  }
  m_notice->setVisible(!text.isEmpty());
}

void ConfigurationBar::logLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  QStringList lines;
  const auto place = [&lines](const QString& what, const QWidget* widget) {
    if (widget == nullptr || !widget->isVisible()) {
      return;
    }
    const QPoint at = GlassCard::mapToHost(widget, widget->rect().center());
    lines << QStringLiteral("%1 at %2,%3").arg(what).arg(at.x()).arg(at.y());
  };
  if (m_withForm) {
    m_form->logPlaces(GlassCard::hostWindow(this));
  }
  place(QStringLiteral("Configuration bar row"), m_row);
  for (const Chooser& chooser : std::as_const(m_choosers)) {
    const QString what = QStringLiteral("Configuration bar %1").arg(chooser.option);
    place(what, chooser.combo != nullptr  ? static_cast<const QWidget*>(chooser.combo)
                : chooser.field != nullptr ? static_cast<const QWidget*>(chooser.field)
                                           : static_cast<const QWidget*>(chooser.label));
    place(what + QStringLiteral(" slider"), chooser.slider);
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_logged) {
    m_logged = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
