#include "inspector.h"
#include "tree_roles.h"
#include "icons/icons.h"
#include "style_editor.h"

#include <QCheckBox>
#include <QColorDialog>
#include <QInputDialog>
#include <QJsonArray>
#include <QLabel>
#include <QPushButton>
#include <QTreeWidget>

#include <algorithm>
#include <utility>

using namespace InspectorDetail;

QString Inspector::objectTip(qint64 id) const {
    const auto row = byId.constFind(id);
    if (row == byId.cend())
        return {};
    const auto [key, value] = formattedMeasure(*row);
    auto tip = QString("%1  ·  %2\n%3   %4\n%5")
        .arg(row->item->text(0), row->item->text(1), key, value, tr("Line %1").arg(row->line));
    if (row->hidden)
        tip += "  ·  " + tr("Hidden");
    if (row->locked)
        tip += "  ·  " + tr("Locked");
    if (row->labelHidden)
        tip += "\n" + tr("Point name hidden");
    if (row->manual)
        tip += "\n" + tr("Manual label position");
    return tip;
}

void Inspector::emitEdits(const QJsonArray &edits, bool batch) {
    if (edits.isEmpty())
        return;
    if (batch)
        emit editRequested({{"op", "batch"}, {"edits", edits}});
    else
        emit editRequested(edits.first().toObject());
}

void Inspector::setSelectedVisibility(bool visible) {
    if (draft || source->isReadOnly())
        return;
    const auto ids = selectedIds();
    QJsonArray edits;
    for (auto id : ids) {
        if (byId.constFind(id)->hidden == visible)
            edits.append(QJsonObject{{"op", "visibility"}, {"name", nameOf(id)}, {"visible", visible}});
    }
    emitEdits(edits, ids.size() > 1);
}

void Inspector::setSelectedLock(bool locked) {
    if (draft || source->isReadOnly())
        return;
    const auto ids = selectedIds();
    QJsonArray edits;
    for (auto id : ids) {
        if (byId.constFind(id)->locked != locked)
            edits.append(QJsonObject{{"op", "lock"}, {"name", nameOf(id)}, {"locked", locked}});
    }
    emitEdits(edits, ids.size() > 1);
}

void Inspector::setSelectedPointName(bool visible) {
    if (draft || source->isReadOnly() || !selectedIsPoint())
        return;
    const auto ids = selectedIds();
    QJsonArray edits;
    for (auto id : ids) {
        if (byId.constFind(id)->labelHidden == visible)
            edits.append(QJsonObject{{"op", "pointlabel"}, {"name", nameOf(id)}, {"visible", visible}});
    }
    emitEdits(edits, ids.size() > 1);
}

void Inspector::updateScene(const QJsonObject &reply, bool newDocument) {
    if (reply.contains("objects")) {
        rebuild(reply["objects"].toArray(), newDocument ? QList<qint64>{} : selectedIds(),
                newDocument ? 0 : selectedId(), newDocument);
        showSelection();
        return;
    }
    const auto displays = reply["displays"].toObject();
    for (auto it = displays.constBegin(); it != displays.constEnd(); ++it) {
        auto row = byId.find(it.key().toLongLong());
        if (row != byId.end())
            row->display = it.value().toString();
    }
    const auto measurements = reply["measurements"].toObject();
    for (auto it = measurements.constBegin(); it != measurements.constEnd(); ++it) {
        auto row = byId.find(it.key().toLongLong());
        if (row != byId.end())
            row->measure = it.value();
    }
    const auto numerical = reply["numericUpdates"].toObject();
    for (auto it = numerical.constBegin(); it != numerical.constEnd(); ++it) {
        auto row = byId.find(it.key().toLongLong());
        if (row != byId.end())
            row->numerical = it.value().toObject();
    }
    if (reply.contains("itemUpdates")) {
        const auto updates = reply["itemUpdates"].toObject();
        for (const auto value : updates) {
            const auto item = value.toObject();
            auto row = byId.find(item["id"].toInteger());
            if (row != byId.end())
                updateAppearance(*row, item);
        }
        showSelection();
        return;
    }
    if (!draft && reply.contains("textEdit"))
        source->setDeclarationLine(byId.value(selectedId()).line);
    if ((!measurements.isEmpty() || !displays.isEmpty() || !numerical.isEmpty()) && selectedIds().size() == 1) {
        if (auto row = byId.constFind(selectedId()); row != byId.cend())
            showMeasure(*row);
    }
}

void Inspector::updateAppearance(Object &row, const QJsonObject &item) {
    row.hidden = item["hidden"].toBool();
    row.locked = item["locked"].toBool();
    row.labelHidden = item["labelHidden"].toBool();
    row.manual = item["offset"].isArray();
    if (row.appearance.value("color") != item["color"])
        row.item->setIcon(0, Icons::object(row.kind, QColor(item["color"].toString())));
    // The defaults come from the declaration. Incremental edits carry just the saved fields.
    if (item.contains("defaultWidth")) {
        row.appearance.insert("defaultWidth", item["defaultWidth"]);
        row.appearance.insert("defaultFontSize", item["defaultFontSize"]);
        row.appearance.insert("defaultPointRadius", item["defaultPointRadius"]);
        row.appearance.insert("quantity", item["quantity"]);
    }
    for (auto key : {"color", "width", "dash", "fill", "opacity", "fillOpacity", "strokeOpacity", "arrow", "fontSize", "pointRadius", "precision", "unit"})
        row.appearance.insert(key, item[key]);
    row.item->setForeground(0, row.hidden ? QBrush(QColor("#858b98")) : QBrush());
    row.item->setForeground(1, QColor(row.hidden ? "#858b98" : "#656c79"));
    row.item->setIcon(1, row.locked ? lockIcon : QIcon());
    row.item->setIcon(eyeColumn, row.hidden ? hiddenIcon : visibleIcon);
    row.item->setData(eyeColumn, Qt::AccessibleTextRole, row.hidden ? tr("Show object") : tr("Hide object"));
}

void Inspector::showSelection() {
    hover(0);
    const auto ids = selectedIds();
    const auto id = selectedId();
    lastPrimary = id;
    const auto row = byId.constFind(id);
    properties->setVisible(row != byId.cend());
    if (row == byId.cend()) {
        source->setDeclarationLine(0);
        emit selectionChanged(0, {});
        emit selectionSetChanged({}, 0, {});
        return;
    }

    const bool multi = ids.size() > 1;
    const auto text = row->item->text(0);
    name->setText(multi ? tr("%1 objects selected").arg(ids.size())
                        : name->fontMetrics().elidedText(text, Qt::ElideRight, 115));
    name->setToolTip(multi ? tr("Primary object: %1").arg(text) : text);
    symbol->setPixmap((multi ? Icons::get(Icons::Objects) : row->item->icon(0))
                          .pixmap({24, 24}, devicePixelRatioF()));
    type->setText(row->item->text(1));
    type->setVisible(!multi);
    editName->setVisible(!multi);
    arrangeButton->setVisible(multi);

    auto state = [&](QCheckBox *box, auto predicate) {
        int checked = 0;
        for (auto selected : ids)
            checked += predicate(*byId.constFind(selected));
        const bool mixed = checked > 0 && checked < ids.size();
        box->setTristate(mixed);
        box->setCheckState(mixed ? Qt::PartiallyChecked : checked ? Qt::Checked : Qt::Unchecked);
    };
    state(visibleCheck, [](const Object &object) { return !object.hidden; });
    state(lockedCheck, [](const Object &object) { return object.locked; });
    const bool points = selectedIsPoint();
    pointLabelCheck->setVisible(points);
    if (points)
        state(pointLabelCheck, [](const Object &object) { return !object.labelHidden; });
    addMeasurement->setVisible(selectedCanMeasure());

    const bool anyLocked = std::ranges::any_of(ids, [this](qint64 selected) {
        return byId.constFind(selected)->locked;
    });
    const bool renderable = selectedHasRenderable();
    const auto current = row->color();
    const bool commonColor = std::ranges::all_of(ids, [this, current](qint64 selected) {
        return byId.constFind(selected)->color() == current;
    });
    for (auto *button : colors) {
        const auto color = button->property("shade").value<QColor>();
        button->setEnabled(!anyLocked && renderable);
        button->setIcon(Icons::swatch(color, commonColor && color == current));
    }
    custom->setEnabled(!anyLocked && renderable);
    editStyleButton->setEnabled(!anyLocked && renderable);
    inputsLabel->setVisible(!multi && !row->inputs.isEmpty());
    const bool legend = !multi && row->kind == "legend";
    series->setVisible(legend);
    if (legend)
        series->setText(tr("Series (%1)").arg(row->inputs.size() - 1));
    inputsLabel->setText(row->isLabel() ? tr("Anchor") :
                         row->kind == "segment" || row->kind == "arrow" || row->kind == "axis"
                             ? tr("Endpoints") : tr("Inputs"));
    const auto count = multi ? 0 : legend ? 1 : row->inputs.size();
    for (int i = 0; i < inputs.size(); ++i) {
        auto *link = inputs[i];
        link->setVisible(i < count);
        if (i >= count)
            continue;
        auto ref = nameOf(row->inputs[i]);
        const bool circle = row->kind == "circle";
        if (circle)
            ref = (i == 0 ? tr("Center %1") : tr("Through %1")).arg(ref);
        link->setFixedWidth(legend ? 58 : circle || count == 1 ? 92 : count == 2 ? 82 : 48);
        link->setText(link->fontMetrics().elidedText(ref, Qt::ElideRight, link->width() - 10));
        link->setAccessibleName(tr("Select %1").arg(ref));
    }
    measureLabel->setVisible(!multi);
    measure->setVisible(!multi);
    if (!multi)
        showMeasure(*row);
    locate->setText(tr("Locate source  ·  Line %1").arg(row->line));
    source->setDeclarationLine(draft ? 0 : row->line);
    // In a multi-selection, dependency handles would be ambiguous drag
    // targets. A single visible construction still exposes hidden inputs.
    const auto refs = multi || row->hidden ? QList<qint64>{} : row->inputs;
    emit selectionChanged(id, refs);
    emit selectionSetChanged(ids, id, refs);
}

std::pair<QString, QString> Inspector::formattedMeasure(const Object &object) {
    auto number = [](const QJsonValue &value) { return QString::number(value.toDouble(), 'g', 9); };
    auto pair = [&](const QJsonValue &value, const QString &pattern) {
        const auto list = value.toArray();
        return list.size() == 2 && list[0].isDouble() && list[1].isDouble()
            ? pattern.arg(number(list[0]), number(list[1])) : tr("Undefined");
    };
    if (object.kind == "scalar") {
        const auto value = object.numerical["value"];
        return {tr("Value"), value.isDouble() ? number(value) : tr("Undefined")};
    }
    if (object.kind == "coords") {
        const auto coord = object.numerical["coord"].toObject();
        auto detail = tr("Origin: %1").arg(pair(coord["origin"], "(%1, %2)")) + "\n" +
                      tr("x: %1, y: %2").arg(pair(coord["xRange"], "[%1, %2]"),
                                             pair(coord["yRange"], "[%1, %2]")) + "\n" +
                      tr("World units: %1").arg(pair(coord["scale"], "(%1, %2)"));
        if (!coord["defined"].toBool(true))
            detail += "\n" + tr("Undefined inputs");
        return {tr("Coordinate bounds"), detail};
    }
    if (object.kind == "plot") {
        const auto plot = object.numerical["plot"].toObject();
        auto detail = pair(plot["domain"], "[%1, %2]");
        if (!plot["defined"].toBool(true))
            detail += "\n" + tr("Undefined inputs");
        return {tr("Domain"), detail};
    }

    if (object.kind == "measure") {
        const QHash<QString, QString> titles{
            {"length", tr("Length")}, {"radius", tr("Radius")}, {"angle", tr("Angle")},
            {"area", tr("Area")}, {"coordinates", tr("Position")}
        };
        return {titles.value(object.appearance["quantity"].toString()),
                object.display.isEmpty() ? tr("Undefined") : object.display};
    }
    const auto value = object.measure;
    auto measureNumber = [](QJsonValue v) { return QString::number(v.toDouble(), 'g', 6); };
    if (value.isArray()) {
        const auto point = value.toArray();
        return {object.isLabel() ? tr("Anchor position") : tr("Position"),
                QString("(%1, %2)").arg(measureNumber(point.at(0)), measureNumber(point.at(1)))};
    }
    const auto &kind = object.kind;
    const auto result = value.isDouble() ? measureNumber(value) : tr("Undefined");
    const bool angle = kind == "angle" || kind == "rightangle";
    if (angle || kind == "line" || kind == "parallel" || kind == "perpendicular"
              || kind == "bisector" || kind == "linebisector" || kind == "tangent")
        return {angle ? tr("Angle") : tr("Direction"), value.isDouble() ? result + "°" : result};
    if (kind == "segment" || kind == "arrow" || kind == "ticks" || kind == "parallelmark" || kind == "axis")
        return {tr("Length"), result};
    if (object.isPoint() || object.isLabel())
        return {object.isLabel() ? tr("Anchor position") : tr("Position"), result};
    return {kind == "triangle" ? tr("Area") : tr("Radius"), result};
}

void Inspector::showMeasure(const Object &object) {
    const auto [key, value] = formattedMeasure(object);
    measureLabel->setText(key);
    measure->setText(value);
    for (int i = 0; i < inputs.size() && i < object.inputs.size(); ++i)
        inputs[i]->setToolTip(objectTip(object.inputs[i]));
    measure->setToolTip(object.kind != "point" ? tr("Calculated from the construction.")
                       : object.locked ? tr("Locked") : tr("Drag the point to move it."));
}

void Inspector::rename() {
    if (selectedIds().size() != 1 || draft || source->isReadOnly() || byId.value(selectedId()).locked)
        return;
    const auto original = nameOf(selectedId());
    auto *dialog = new QInputDialog(this);
    dialog->setWindowTitle(tr("Rename object"));
    dialog->setLabelText(tr("New name for this object and all references"));
    dialog->setTextValue(original);
    connect(dialog, &QInputDialog::textValueSelected, this, [this, original](const QString &replacement) {
        if (replacement != original)
            emit editRequested({{"op", "rename"}, {"name", original}, {"to", replacement}});
    });
    openInput(dialog);
}

void Inspector::changeColor(QColor color) {
    const auto ids = selectedIds();
    const auto primary = byId.constFind(selectedId());
    if (ids.isEmpty() || primary == byId.cend() || draft || source->isReadOnly() ||
        std::ranges::any_of(ids, [this](qint64 id) { return byId.constFind(id)->locked; }))
        return;
    QHash<QString, QColor> originals;
    const auto names = selectedNames();
    for (auto id : ids)
        originals.insert(nameOf(id), byId.constFind(id)->color());
    auto change = [this, names, originals](const QColor &selected) {
        if (!selected.isValid())
            return;
        QJsonArray edits;
        for (const auto &target : names) {
            if (originals.value(target) != selected)
                edits.append(QJsonObject{{"op", "style"}, {"name", target}, {"color", selected.name()}});
        }
        emitEdits(edits, names.size() > 1);
    };
    if (color.isValid())
        return change(color);
    auto *dialog = new QColorDialog(primary->color(), this);
    dialog->setOption(QColorDialog::DontUseNativeDialog);
    dialog->setWindowTitle(tr("Object color"));
    connect(dialog, &QColorDialog::colorSelected, this, change);
    openInput(dialog);
}

void Inspector::editStyle() {
    const auto ids = selectedIds();
    const auto row = byId.constFind(selectedId());
    if (ids.isEmpty() || row == byId.cend() || draft || source->isReadOnly() ||
        std::ranges::any_of(ids, [this](qint64 id) { return byId.constFind(id)->locked; }))
        return;
    const bool batch = ids.size() > 1;
    QSet<QString> allowed, mixed;
    if (batch) {
        auto fields = [](const Object &object) {
            QSet<QString> result{"color", "opacity"};
            const auto &style = object.appearance;
            if (style["defaultFontSize"].isDouble()) {
                result.insert("fontSize");
                if (style["defaultPointRadius"].isDouble())
                    result.insert("pointRadius");
            } else {
                result.unite({"width", "dash", "strokeOpacity"});
                if (object.kind == "arrow")
                    result.insert("arrow");
                if (object.kind == "circle" || object.kind == "incircle" ||
                    object.kind == "circumcircle" || object.kind == "triangle")
                    result.unite({"fill", "fillOpacity"});
            }
            if (object.kind == "measure")
                result.unite({"unit", "precision"});
            return result;
        };
        auto effective = [](const Object &object, const QString &key) -> QJsonValue {
            const auto &style = object.appearance;
            if (!style[key].isNull() && !style[key].isUndefined())
                return style[key];
            if (key == "width") return style["defaultWidth"];
            if (key == "fontSize") return style["defaultFontSize"];
            if (key == "pointRadius") return style["defaultPointRadius"];
            if (key == "opacity" || key == "fillOpacity" || key == "strokeOpacity") return 1.;
            if (key == "dash") return "solid";
            if (key == "arrow") return "end";
            if (key == "fill") return "none";
            if (key == "precision") return 2;
            if (key == "unit") return style["quantity"].toString() == "angle" ? "deg" : "none";
            return QJsonValue();
        };
        allowed = fields(*row);
        for (auto id : ids) {
            const auto &object = *byId.constFind(id);
            allowed.intersect(fields(object));
            if (object.appearance["quantity"] != row->appearance["quantity"])
                allowed.remove("unit");
        }
        for (const auto &key : allowed) {
            const auto initial = effective(*row, key);
            if (std::ranges::any_of(ids, [&](qint64 id) {
                    return effective(*byId.constFind(id), key) != initial;
                }))
                mixed.insert(key);
        }
    }
    const auto title = batch ? tr("%1 objects selected").arg(ids.size()) : row->item->text(0);
    auto *dialog = new StyleEditor(title, row->kind, row->appearance, this, allowed, mixed, batch);
    const auto names = selectedNames();
    connect(dialog, &StyleEditor::editRequested, this, [this, names, batch](const QJsonObject &command) {
        QJsonArray edits;
        for (const auto &target : names) {
            auto edit = command;
            edit["name"] = target;
            edits.append(edit);
        }
        emitEdits(edits, batch);
    });
    openInput(dialog);
}
