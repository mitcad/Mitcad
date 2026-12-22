// SPDX-License-Identifier: MIT
#pragma once

// A component's design policy as the Browser's rows show it (mitcad#4042):
// the badge after the name of a component's row and the Root row, its words
// and its tooltip. The policy is the `components` query's `policy` of the
// component (mitcad#220, its `preset`: hybrid, part, assembly, or null for
// settings that are no preset). Header only, so that the panel's unit tests
// need no source of its own.

#include <QCoreApplication>
#include <QString>
#include <QStringList>

namespace mitcad {

// The badge's kind, the preset's id as the model gives it ("hybrid",
// "part", "assembly", "drawing") or "custom" for a policy that is no preset;
// "" for a row without a policy (no badge).
inline QString browserPolicyKind(const QString& preset, bool known) {
  if (!known) {
    return QString();
  }
  if (preset == QLatin1String("hybrid") || preset == QLatin1String("part") || preset == QLatin1String("assembly") ||
      preset == QLatin1String("drawing")) {
    return preset;
  }
  return QStringLiteral("custom");
}

// The badge's word: the presets' names as the Design Policy dialog gives
// them (the part preset is Component there, docs/naming.md), Custom for
// any other policy.
inline QString browserPolicyText(const QString& kind) {
  if (kind == QLatin1String("hybrid")) {
    return QCoreApplication::translate("BrowserPolicy", "Hybrid");
  }
  if (kind == QLatin1String("part")) {
    return QCoreApplication::translate("BrowserPolicy", "Component");
  }
  if (kind == QLatin1String("assembly")) {
    return QCoreApplication::translate("BrowserPolicy", "Assembly");
  }
  // Drawing Only (mitcad#5815).
  if (kind == QLatin1String("drawing")) {
    return QCoreApplication::translate("BrowserPolicy", "Drawing Only");
  }
  if (kind == QLatin1String("custom")) {
    return QCoreApplication::translate("BrowserPolicy", "Custom");
  }
  return QString();
}

// A setting's words in the badge's tooltip (the `policy` object's keys).
inline QString browserPolicySettingText(const QString& key) {
  if (key == QLatin1String("sketches")) {
    return QCoreApplication::translate("BrowserPolicy", "sketches");
  }
  if (key == QLatin1String("features")) {
    return QCoreApplication::translate("BrowserPolicy", "features");
  }
  if (key == QLatin1String("components")) {
    return QCoreApplication::translate("BrowserPolicy", "components");
  }
  if (key == QLatin1String("attach_to_others")) {
    return QCoreApplication::translate("BrowserPolicy", "sketches on other components");
  }
  if (key == QLatin1String("attachments_from_others")) {
    return QCoreApplication::translate("BrowserPolicy", "sketches of other components on it");
  }
  if (key == QLatin1String("first_sketch_attaches")) {
    return QCoreApplication::translate("BrowserPolicy", "its first sketch on other components");
  }
  if (key == QLatin1String("first_sketch_attachments_from_others")) {
    return QCoreApplication::translate("BrowserPolicy", "first sketches of other components on it");
  }
  if (key == QLatin1String("reference_others")) {
    return QCoreApplication::translate("BrowserPolicy", "references to other components");
  }
  if (key == QLatin1String("references_from_others")) {
    return QCoreApplication::translate("BrowserPolicy", "references from other components");
  }
  return key;
}

// The badge's tooltip: the policy's name and what it allows, in words; for
// Custom the settings it does not allow (`off`, the `policy` object's keys
// whose value is false, in the model's order).
inline QString browserPolicyTip(const QString& kind, const QStringList& off) {
  if (kind == QLatin1String("hybrid")) {
    return QCoreApplication::translate("BrowserPolicy", "Design policy: Hybrid. Everything allowed.");
  }
  if (kind == QLatin1String("part")) {
    return QCoreApplication::translate("BrowserPolicy",
                                       "Design policy: Component. Sketches and features, no components.");
  }
  if (kind == QLatin1String("assembly")) {
    return QCoreApplication::translate("BrowserPolicy",
                                       "Design policy: Assembly. Components, no sketches or features.");
  }
  if (kind == QLatin1String("drawing")) {
    return QCoreApplication::translate("BrowserPolicy",
                                       "Design policy: Drawing Only. Drawings and purchased items, no model "
                                       "geometry or components.");
  }
  if (kind != QLatin1String("custom")) {
    return QString();
  }
  QStringList words;
  for (const QString& key : off) {
    words << browserPolicySettingText(key);
  }
  if (words.isEmpty()) {
    return QCoreApplication::translate("BrowserPolicy", "Design policy: Custom.");
  }
  return QCoreApplication::translate("BrowserPolicy", "Design policy: Custom. Not allowed: %1.")
      .arg(words.join(QStringLiteral(", ")));
}

} // namespace mitcad
