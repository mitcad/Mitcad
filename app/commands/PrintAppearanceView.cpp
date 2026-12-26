// SPDX-License-Identifier: MIT
#include "PrintAppearanceView.hpp"

#include <algorithm>
#include <cmath>

#include <QLocale>
#include <QObject>

namespace mitcad {

namespace {

void addLook(QVector<PrintAppearanceReport::Look>& looks, const QJsonObject& entry) {
  const PrintAppearanceReport::Look look{entry.value(QStringLiteral("appearance")).toString(),
                                         entry.value(QStringLiteral("name")).toString()};
  if (!looks.contains(look)) {
    looks.append(look);
  }
}

QString namesOf(const QVector<PrintAppearanceReport::Look>& looks) {
  QStringList names;
  for (const PrintAppearanceReport::Look& look : looks) {
    if (!look.name.isEmpty()) {
      names << look.name;
    }
  }
  return names.join(QStringLiteral(", "));
}

// How light a triangle is drawn: full towards the light, which comes from
// above over the front's left, half at the side of it.
double lightOn(const std::array<std::array<double, 3>, 3>& p) {
  std::array<double, 3> a{};
  std::array<double, 3> b{};
  for (std::size_t c = 0; c < 3; ++c) {
    a[c] = p[1][c] - p[0][c];
    b[c] = p[2][c] - p[0][c];
  }
  const std::array<double, 3> n{a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
  const double length = std::sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
  if (length <= 0.0) {
    return 1.0;
  }
  const double towards = (-0.4 * n[0] - 0.5 * n[1] + 0.768 * n[2]) / length;
  return 0.75 + 0.25 * towards;
}

QRgb lit(const QColor& color, double light) {
  return qRgb(static_cast<int>(std::lround(color.red() * light)), static_cast<int>(std::lround(color.green() * light)),
              static_cast<int>(std::lround(color.blue() * light)));
}

} // namespace

QVector<PrintSmoothKind> printSmoothKinds() {
  return {
      {QStringLiteral("holes"), QObject::tr("Holes"), QObject::tr("Holes and round openings stay smooth"), true},
      {QStringLiteral("threads"), QObject::tr("Threads"),
       QObject::tr("Threads, modeled and cosmetic, inside and outside, stay smooth"), true},
      {QStringLiteral("machine_elements"), QObject::tr("Machine Elements"),
       QObject::tr("The faces of gears, pulleys and bearings stay smooth"), true},
      {QStringLiteral("fits_and_joints"), QObject::tr("Fits and Joints"),
       QObject::tr("Snap fits, lips and grooves, finger joints, mortises, tenons and T-nut slots stay smooth"), true},
      {QStringLiteral("print_bed_face"), QObject::tr("Print Bed Face"),
       QObject::tr("The face the body lies on on the print bed stays smooth"), true},
      {QStringLiteral("fillets_and_chamfers"), QObject::tr("Fillets and Chamfers"),
       QObject::tr("Rounded and beveled edges stay smooth"), false},
      {QStringLiteral("emboss"), QObject::tr("Emboss"), QObject::tr("Raised and sunken text and shapes stay smooth"),
       false},
  };
}

QString printSmoothLabel(const QString& label, int faces) {
  return faces > 0 ? QStringLiteral("%1 (%2)").arg(label, QLocale().toString(faces)) : label;
}

Selection normalizedPrintPicks(const Selection& picks) {
  Selection kept;
  const auto of = [&kept](SelectKind kind, const QString& body, const QString& name) {
    return std::find_if(kept.begin(), kept.end(), [&](const SelectionItem& item) {
      return item.kind == kind && item.owner == body && item.name == name;
    });
  };
  for (const SelectionItem& item : picks) {
    if (item.kind == SelectKind::Body) {
      if (of(SelectKind::Body, item.owner, QString()) != kept.end()) {
        continue;
      }
      kept.erase(std::remove_if(kept.begin(), kept.end(),
                                [&item](const SelectionItem& face) { return face.owner == item.owner; }),
                 kept.end());
      SelectionItem body = item;
      body.name.clear();
      kept.append(body);
    } else if (item.kind == SelectKind::Face) {
      if (const auto again = of(SelectKind::Face, item.owner, item.name); again != kept.end()) {
        kept.erase(again);
      } else {
        kept.append(item);
      }
    }
  }
  return kept;
}

bool leftOutOfBody(const SelectionItem& item, const Selection& picks) {
  return item.kind == SelectKind::Face &&
         std::any_of(picks.begin(), picks.end(), [&item](const SelectionItem& other) {
           return other.kind == SelectKind::Body && other.owner == item.owner;
         });
}

QVector<PrintPick> printPicksOf(const Selection& picks) {
  QVector<PrintPick> bodies;
  for (const SelectionItem& item : picks) {
    if (item.kind != SelectKind::Body && item.kind != SelectKind::Face) {
      continue;
    }
    auto body = std::find_if(bodies.begin(), bodies.end(),
                             [&item](const PrintPick& pick) { return pick.body == item.owner; });
    if (body == bodies.end()) {
      bodies.append(PrintPick{item.owner, false, {}});
      body = bodies.end() - 1;
    }
    if (item.kind == SelectKind::Body) {
      body->whole = true;
    } else {
      body->faces << item.name;
    }
  }
  return bodies;
}

Selection printPicksOfSetting(const QString& body, const QString& occurrence, const QJsonObject& setting) {
  Selection picks;
  if (setting.value(QStringLiteral("scope")).toString() != QStringLiteral("only")) {
    picks.append(SelectionItem{SelectKind::Body, body, QString(), QString(), occurrence});
  }
  for (const QJsonValue& face : setting.value(QStringLiteral("faces")).toArray()) {
    picks.append(SelectionItem{SelectKind::Face, body, face.toString(), QString(), occurrence});
  }
  return picks;
}

QString printPicksText(const Selection& picks, const QHash<QString, QString>& names) {
  QStringList parts;
  for (const PrintPick& pick : printPicksOf(picks)) {
    const QString name = names.value(pick.body);
    const int faces = static_cast<int>(pick.faces.size());
    if (!pick.whole) {
      parts << QObject::tr("%n face(s) of %1", nullptr, faces).arg(name);
    } else if (faces > 0) {
      parts << QObject::tr("%1 without %n face(s)", nullptr, faces).arg(name);
    } else {
      parts << name;
    }
  }
  return parts.join(QStringLiteral(", "));
}

QJsonObject printAppearanceSetting(const PrintPick& pick, const PrintAppearanceValues& values) {
  return QJsonObject{
      {QStringLiteral("depth"), values.depth},
      {QStringLiteral("detail"), values.detail},
      {QStringLiteral("scope"), pick.whole ? QStringLiteral("all_but") : QStringLiteral("only")},
      {QStringLiteral("faces"), QJsonArray::fromStringList(pick.faces)},
      {QStringLiteral("exclude"), QJsonArray::fromStringList(values.exclude)},
  };
}

QJsonArray printAppearanceLookCommands(const PrintPick& pick, const QString& appearance, const QJsonObject& body,
                                       const QJsonArray& faces) {
  const auto onFaces = [&pick](const QStringList& names, const QJsonValue& look) {
    return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_face_appearance")},
                       {QStringLiteral("uid"), pick.body},
                       {QStringLiteral("faces"), QJsonArray::fromStringList(names)},
                       {QStringLiteral("appearance"), look}};
  };
  QJsonArray commands;
  if (!pick.whole) {
    commands.append(onFaces(pick.faces, appearance));
    return commands;
  }
  if (pick.faces.isEmpty()) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_body_appearance")},
                                {QStringLiteral("uid"), pick.body},
                                {QStringLiteral("appearance"), appearance}});
    // A face's own appearance covers the body's; one that follows a
    // feature, or that a face kept from where it came, is covered by one
    // of the face's own.
    QStringList own;
    QStringList others;
    for (const QJsonValue& value : body.value(QStringLiteral("face_appearances")).toArray()) {
      const QJsonObject entry = value.toObject();
      if (entry.contains(QStringLiteral("face")) && !entry.value(QStringLiteral("kept")).toBool()) {
        own << entry.value(QStringLiteral("face")).toString();
      } else {
        for (const QJsonValue& face : entry.value(QStringLiteral("faces")).toArray()) {
          others << face.toString();
        }
      }
    }
    if (!own.isEmpty()) {
      commands.append(onFaces(own, QJsonValue()));
    }
    if (!others.isEmpty()) {
      commands.append(onFaces(others, appearance));
    }
    return commands;
  }
  QStringList names;
  for (const QJsonValue& value : faces) {
    const QJsonArray all = value.toObject().value(QStringLiteral("names")).toArray();
    const bool left = std::any_of(all.begin(), all.end(),
                                  [&pick](const QJsonValue& name) { return pick.faces.contains(name.toString()); });
    if (!left && !all.isEmpty()) {
      names << all.first().toString();
    }
  }
  if (!names.isEmpty()) {
    commands.append(onFaces(names, appearance));
  }
  return commands;
}

QVector<QJsonObject> printAppearanceQueries(const QVector<PrintPick>& picks, const PrintAppearanceValues& values,
                                            const QString& appearance, const QString& folder, int triangles) {
  QVector<QJsonObject> queries;
  const int each = picks.isEmpty() ? 0 : triangles / static_cast<int>(picks.size());
  for (const PrintPick& pick : picks) {
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("print_appearance")},
                      {QStringLiteral("body"), pick.body},
                      {QStringLiteral("setting"), printAppearanceSetting(pick, values)}};
    if (!appearance.isEmpty()) {
      query.insert(QStringLiteral("appearance"), appearance);
    }
    if (!folder.isEmpty()) {
      query.insert(QStringLiteral("design_folder"), folder);
    }
    if (each > 0) {
      query.insert(QStringLiteral("mesh"), each);
    }
    queries.append(query);
  }
  return queries;
}

QVector<QJsonObject> printAppearanceChecks(const QVector<QJsonObject>& queries) {
  QVector<QJsonObject> checks = queries;
  for (QJsonObject& query : checks) {
    query.remove(QStringLiteral("mesh"));
    query.insert(QStringLiteral("check"), true);
  }
  return checks;
}

PrintAppearanceReport printAppearanceReport(const QVector<QJsonObject>& answers) {
  PrintAppearanceReport report;
  for (const QJsonObject& answer : answers) {
    report.picked += answer.value(QStringLiteral("picked")).toInt();
    report.relief += answer.value(QStringLiteral("relief")).toInt();
    report.leftOut += answer.value(QStringLiteral("left_out")).toInt();
    report.curved += answer.value(QStringLiteral("curved")).toInt();
    report.noImage += answer.value(QStringLiteral("no_image")).toInt();
    report.flat += answer.value(QStringLiteral("flat")).toInt();
    const QJsonObject kinds = answer.value(QStringLiteral("kinds")).toObject();
    for (auto kind = kinds.constBegin(); kind != kinds.constEnd(); ++kind) {
      report.kinds[kind.key()] += kind.value().toInt();
    }
    for (const QJsonValue& look : answer.value(QStringLiteral("without_image")).toArray()) {
      addLook(report.withoutImage, look.toObject());
      addLook(report.looks, look.toObject());
    }
    for (const QJsonValue& look : answer.value(QStringLiteral("flat_images")).toArray()) {
      addLook(report.flatImages, look.toObject());
    }
    for (const QJsonValue& value : answer.value(QStringLiteral("amounts")).toArray()) {
      const QJsonObject look = value.toObject();
      addLook(report.looks, look);
      const double amount = look.value(QStringLiteral("amount")).toDouble();
      report.amount = std::max(report.amount.value_or(0.0), amount);
    }
    const qint64 triangles = static_cast<qint64>(answer.value(QStringLiteral("triangles")).toDouble());
    report.triangles += triangles;
    report.most = std::max(report.most, triangles);
  }
  return report;
}

QString printTrianglesText(const PrintAppearanceReport& report) {
  // The count to three digits: the estimate is no better.
  double step = 1.0;
  while (static_cast<double>(report.triangles) / step >= 1000.0) {
    step *= 10.0;
  }
  const qint64 shown = static_cast<qint64>(std::llround(static_cast<double>(report.triangles) / step) * step);
  return QObject::tr("About %1 triangles in the print").arg(QLocale().toString(shown));
}

QString printTrianglesWarning(const PrintAppearanceReport& report) {
  if (report.most <= kManyPrintTriangles) {
    return QString();
  }
  return QObject::tr("Slicers get slow with a body of over 2 million triangles. A larger Detail makes fewer.");
}

QString printCurvedText(const PrintAppearanceReport& report) {
  if (report.curved == 0) {
    return QString();
  }
  return QObject::tr("%n picked face(s) stay smooth: only flat and cylindrical faces get relief.", nullptr,
                     report.curved);
}

QString printNoImageText(const PrintAppearanceReport& report) {
  QStringList lines;
  const bool bare = std::any_of(report.withoutImage.begin(), report.withoutImage.end(),
                                [](const PrintAppearanceReport::Look& look) { return look.name.isEmpty(); });
  if (const QString names = namesOf(report.withoutImage); !names.isEmpty()) {
    lines << QObject::tr("%1 has no height image, so its faces stay smooth. Add one as its Displacement map in Edit "
                         "Appearances, or choose another appearance.")
                 .arg(names);
  } else if (bare) {
    lines << QObject::tr("Some of the faces have no appearance, so they stay smooth. Choose one with a height image.");
  }
  if (const QString names = namesOf(report.flatImages); !names.isEmpty()) {
    lines << QObject::tr("The height image of %1 is all one height, so its faces stay smooth.").arg(names);
  }
  return lines.join(QLatin1Char('\n'));
}

QString printAppearanceLog(const PrintAppearanceReport& report) {
  QStringList kinds;
  for (const PrintSmoothKind& kind : printSmoothKinds()) {
    if (const int faces = report.kinds.value(kind.id); faces > 0) {
      kinds << QStringLiteral("%1 %2").arg(kind.id).arg(faces);
    }
  }
  return QStringLiteral("relief on %1 of %2 faces, %3 left out, %4 curved, %5 without an image, %6 flat; "
                        "%7 triangles; kinds %8")
      .arg(report.relief)
      .arg(report.picked)
      .arg(report.leftOut)
      .arg(report.curved)
      .arg(report.noImage)
      .arg(report.flat)
      .arg(report.triangles)
      .arg(kinds.isEmpty() ? QStringLiteral("none") : kinds.join(QStringLiteral(", ")));
}

QJsonObject printAppearanceOverlayJson(const QVector<QJsonObject>& answers) {
  QJsonArray meshes;
  for (const QJsonObject& answer : answers) {
    const QJsonObject mesh = answer.value(QStringLiteral("mesh")).toObject();
    if (!mesh.isEmpty()) {
      meshes.append(mesh);
    }
  }
  if (meshes.isEmpty()) {
    return {};
  }
  return QJsonObject{{QStringLiteral("print_appearance"), meshes},
                     {QStringLiteral("title"), QObject::tr("Print Appearance")}};
}

void addPrintAppearanceOverlay(const QJsonObject& json, const QColor& smooth, PrintOverlay& overlay) {
  const QJsonArray meshes = json.value(QStringLiteral("print_appearance")).toArray();
  if (meshes.isEmpty()) {
    return;
  }
  overlay.surface = true;
  overlay.printAppearance = true;
  overlay.title = json.value(QStringLiteral("title")).toString();
  QColor relief;
  bool anySmooth = false;
  for (const QJsonValue& value : meshes) {
    const QJsonObject mesh = value.toObject();
    const QJsonArray placements = mesh.value(QStringLiteral("placements")).toArray();
    for (const QJsonValue& entry : mesh.value(QStringLiteral("groups")).toArray()) {
      const QJsonObject group = entry.toObject();
      const QString state = group.value(QStringLiteral("state")).toString();
      const QJsonArray positions = group.value(QStringLiteral("positions")).toArray();
      if (state == QStringLiteral("not_picked") || positions.isEmpty()) {
        continue;
      }
      const bool raised = state == QStringLiteral("relief");
      QColor color = smooth;
      if (raised) {
        const QJsonArray rgb = group.value(QStringLiteral("color")).toArray();
        const auto part = [&rgb](int i) { return static_cast<float>(std::clamp(rgb.at(i).toDouble(0.5), 0.0, 1.0)); };
        color = QColor::fromRgbF(part(0), part(1), part(2));
        if (!relief.isValid()) {
          relief = color;
        }
      } else {
        anySmooth = true;
      }
      for (const QJsonValue& placement : placements) {
        std::array<double, 12> t{};
        const QJsonArray rows = placement.toArray();
        for (int i = 0; i < 12; ++i) {
          t[static_cast<std::size_t>(i)] = rows.at(i).toDouble();
        }
        for (qsizetype at = 0; at + 9 <= positions.size(); at += 9) {
          std::array<std::array<double, 3>, 3> corners{};
          for (std::size_t corner = 0; corner < 3; ++corner) {
            std::array<double, 3> p{};
            for (std::size_t c = 0; c < 3; ++c) {
              p[c] = positions.at(at + static_cast<qsizetype>(3 * corner + c)).toDouble();
            }
            for (std::size_t row = 0; row < 3; ++row) {
              corners[corner][row] =
                  t[4 * row] * p[0] + t[4 * row + 1] * p[1] + t[4 * row + 2] * p[2] + t[4 * row + 3];
            }
          }
          const QRgb shade = lit(color, lightOn(corners));
          for (const std::array<double, 3>& corner : corners) {
            for (const double number : corner) {
              overlay.shaded.push_back(static_cast<float>(number));
            }
            overlay.shadedColors.push_back(shade);
          }
        }
      }
    }
  }
  if (relief.isValid()) {
    overlay.legend.emplace_back(relief, QObject::tr("Relief"));
  }
  if (anySmooth) {
    overlay.legend.emplace_back(smooth, QObject::tr("Stays smooth"));
  }
}

} // namespace mitcad
