#include "inspector.h"
#include "theme.h"
#include <QScrollArea>
#include <QScrollBar>
#include "tree_roles.h"
#include "icons/icons.h"
#include "style_editor.h"
#include "expression_input.h"
#include "math_preview.h"
#include "plane_curve_fields.h"
#include "region_input.h"
#include "curve_operation_input.h"

#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QTableWidget>
#include <QHeaderView>
#include <QStringListModel>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLineEdit>
#include <QRegularExpression>
#include <QSignalBlocker>
#include <QSlider>
#include <QStyle>
#include <QTabWidget>
#include <QVBoxLayout>
#include <QColorDialog>
#include <QInputDialog>
#include <QJsonArray>
#include <QLabel>
#include <QPushButton>
#include <QTreeWidget>

#include <algorithm>
#include <cmath>
#include <charconv>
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
    if (undefinedIds.contains(id))
        tip += "\n" + tr("Undefined");
    const auto reasons = issuesById.value(id);
    if (!reasons.isEmpty())
        tip += "\n" + reasons.join("\n");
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
    if (draft || source->isReadOnly() || !selectedHasRenderable())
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
        if (row != byId.end()) {
            const auto fields = it.value().toObject();
            for (auto field = fields.constBegin(); field != fields.constEnd(); ++field)
                row->numerical.insert(field.key(), field.value());
        }
    }
    if (reply.contains("itemUpdates")) {
        bool regroup=false;
        const auto updates = reply["itemUpdates"].toObject();
        for (const auto value : updates) {
            const auto item = value.toObject();
            auto row = byId.find(item["id"].toInteger());
            if (row != byId.end()) {
                regroup|=row->autoHelper!=item["autoHelper"].toBool();
                updateAppearance(*row, item);
            }
        }
        if(regroup)regroupHelpers();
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

void Inspector::setDiagnostics(const QJsonArray &details, const QJsonArray &unavailableObjects) {
    QHash<qint64, QStringList> next;
    QSet<qint64> unavailable;
    QSet<qint64> affected = undefinedIds;
    for (auto it = issuesById.cbegin(); it != issuesById.cend(); ++it) affected.insert(it.key());
    for (const auto &value : details) {
        const auto row = value.toObject();
        const auto id = row["objectId"].toInteger();
        const auto message = row["message"].toString();
        if (id > 0 && !message.isEmpty()) {
            next[id].append(message);
            affected.insert(id);
        }
    }
    for (const auto &v : unavailableObjects) {
        const auto id = v.toInteger();
        if (id > 0) { unavailable.insert(id); affected.insert(id); }
    }
    const auto priorIssues = std::exchange(issuesById, std::move(next));
    const auto priorUndefined = std::exchange(undefinedIds, std::move(unavailable));
    const bool hasIssues = !issuesById.isEmpty() || !undefinedIds.isEmpty();
    if (objects->isColumnHidden(diagnosticColumn) == hasIssues)
        objects->setColumnHidden(diagnosticColumn, !hasIssues);
    const auto icon = style()->standardIcon(QStyle::SP_MessageBoxWarning);
    for (const auto id : affected) {
        const auto it = byId.constFind(id);
        if (it == byId.cend()) continue;
        const auto messages = issuesById.value(id);
        if (priorIssues.value(id) == messages && priorUndefined.contains(id) == undefinedIds.contains(id)) continue;
        const bool undefined = undefinedIds.contains(id);
        QString text = undefined ? tr("Undefined") : QString();
        if (!messages.isEmpty()) text += (text.isEmpty() ? QString() : "\n") + messages.join("\n");
        it->item->setIcon(diagnosticColumn, text.isEmpty() ? QIcon() : icon);
        it->item->setToolTip(diagnosticColumn, text);
        it->item->setData(diagnosticColumn, Qt::AccessibleTextRole, text);
    }
    updateSelectedDiagnostic();
}

void Inspector::updateSelectedDiagnostic() {
    if (!objectDiagnostic) return;
    const auto ids = selectedIds();
    if (ids.size() != 1) { objectDiagnostic->hide(); return; }
    const auto id = ids.front();
    const auto messages = issuesById.value(id);
    const bool undefined = undefinedIds.contains(id);
    if (messages.isEmpty() && !undefined) { objectDiagnostic->hide(); return; }
    QString text = undefined ? tr("Undefined") : tr("Warning");
    if (!messages.isEmpty()) text += ": " + messages.join(" · ");
    objectDiagnostic->setText(text);
    objectDiagnostic->setToolTip(text);
    objectDiagnostic->show();
}

void Inspector::setSourceError(const QString &message, int line) {
    if (!sourceError) return;
    sourceErrorLine = line > 0 && line <= source->blockCount() ? line : 0;
    sourceError->setText(message);
    sourceError->setToolTip(message);
    sourceError->setVisible(!message.isEmpty());
    sourceErrorLocate->setVisible(!message.isEmpty() && sourceErrorLine > 0);
    source->setDiagnosticLine(message.isEmpty() ? 0 : sourceErrorLine);
}

void Inspector::locateDiagnosticLine(int line) {
    if (line <= 0 || line > source->blockCount()) return;
    tabs->setCurrentIndex(1);
    source->locateDeclaration(line);
}

void Inspector::updateAppearance(Object &row, const QJsonObject &item) {
    row.autoHelper = item["autoHelper"].toBool();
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
    row.item->setForeground(0, row.hidden ? QBrush(Theme::colors().subtle) : QBrush());
    row.item->setForeground(1, (row.hidden ? Theme::colors().subtle : Theme::colors().muted));
    row.item->setIcon(1, row.locked ? lockIcon : QIcon());
    row.item->setIcon(eyeColumn, row.renderable() ? (row.hidden ? hiddenIcon : visibleIcon) : QIcon());
    row.item->setData(eyeColumn, Qt::AccessibleTextRole,
                      row.renderable() ? (row.hidden ? tr("Show object") : tr("Hide object")) : QString());
}

void Inspector::showSelection() {
    hover(0);
    const auto ids = selectedIds();
    const auto id = selectedId();
    if (propertyScroll->property("selectedId").toLongLong() != id) {
        propertyScroll->setProperty("selectedId", id);
        propertyScroll->verticalScrollBar()->setValue(0);
    }
    lastPrimary = id;
    const auto row = byId.constFind(id);
    properties->setVisible(row != byId.cend());
    propertyScroll->setVisible(row != byId.cend());
    updateSelectedDiagnostic();
    if (sliderGesture && (ids.size() != 1 || id != sliderGesture)) cancelSliderDrag();
    if (row == byId.cend()) {
        updateNumericalControls();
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
    type->setText(row->autoHelper?tr("Automatic helper"):row->item->text(1));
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
    visibleCheck->setEnabled(renderable);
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
    inputsLabel->setText(row->kind == "geometryvalue" ? tr("Geometry object") : row->isLabel() ? tr("Anchor") :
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
    measureLabel->setVisible(!multi && row->kind != "function");
    measure->setVisible(!multi && row->kind != "function");
    if (!multi)
        showMeasure(*row);
    else
        updateNumericalControls();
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
    if (object.kind == "scalar" || object.kind == "slider" || object.kind == "geometryvalue") {
        const auto value = object.numerical["value"];
        QString caption = tr("Value");
        if (object.kind == "geometryvalue") {
            const auto unit = object.numerical["geometryValue"].toObject()["unit"].toString();
            if (unit == "rad") caption = tr("Value (rad)");
            else if (unit == "world2") caption = tr("Value (world units²)");
            else if (unit == "world") caption = tr("Value (world units)");
            else if(unit=="parameter")caption=tr("Curve parameter");
        }
        return {caption, value.isDouble() ? number(value) : tr("Undefined")};
    }
    if (object.kind == "function") {
        const auto definition = object.numerical["function"].toObject();
        return {tr("Definition"), QString("%1(%2)").arg(object.item->text(0), definition["parameter"].toString())};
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
    if(object.numerical["curveOperationInfo"].isObject()){
        const auto info=object.numerical["curveOperationInfo"].toObject();
        if(!info["defined"].toBool())return {tr("Curve operation"),tr("Undefined inputs")};
        QString detail;
        if(info["residual"].isDouble())detail=tr("Residual: %1").arg(QString::number(info["residual"].toDouble(),'g',6));
        if(info["domain"].isArray()){
            const auto domain=info["domain"].toArray();
            if(domain.size()==2)detail+=tr("\nParameter interval: %1 to %2").arg(domain[0].toDouble()).arg(domain[1].toDouble());
        }
        if(info["sampledLocus"].toBool())detail+="\n"+tr("Numerical trajectory");
        if(info["approximationResolution"].isDouble()&&info["approximationResolution"].toDouble()>0.)detail+="\n"+tr("Drawing approximation: %1 world units").arg(QString::number(info["approximationResolution"].toDouble(),'g',5));
        return {tr("Curve operation"),detail.trimmed().isEmpty()?tr("Defined"):detail.trimmed()};
    }
    if (object.kind=="region") {
        const auto info=object.numerical["regionInfo"].toObject();
        if(!info["defined"].toBool())return {tr("Region"),tr("Undefined inputs")};
        auto text=tr("%1 components, %2 holes").arg(info["components"].toInt()).arg(info["holes"].toInt());
        if(info["areaEstimate"].isDouble())text+="\n"+tr("Estimated area: %1").arg(QString::number(info["areaEstimate"].toDouble(),'g',7));
        return {tr("Region"),text};
    }
    if (object.kind=="path" || object.kind=="closedpath") {
        const auto info=object.numerical["pathInfo"].toObject();
        return {tr("Path segments"),tr("%1 segments, %2 point references").arg(info["segments"].toArray().size()).arg(info["pointIds"].toArray().size())};
    }
    if (object.kind == "conic") {
        const auto info=object.numerical["plot"].toObject();
        return {tr("Classification"), PlaneCurveFields::classification(info["class"].toString())};
    }
    if (object.kind == "implicit") {
        const auto info=object.numerical["plot"].toObject();
        return {tr("Domain"), info["defined"].toBool() ? tr("Coordinate-system bounds") : tr("Undefined inputs")};
    }
    if (object.kind == "plot" || object.kind == "parametric" || object.kind == "polar") {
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
              || kind == "bisector" || kind == "linebisector" || kind == "tangent" || kind=="tangentat" || kind=="leveltangent")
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
    updateNumericalControls();
    measure->setToolTip(object.kind == "expressionpoint" ? tr("Edit the expressions or move the input objects. This point cannot be dragged directly.")
                       : object.kind != "point" ? tr("Calculated from the construction.")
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
    if (ids.isEmpty() || primary == byId.cend() || draft || source->isReadOnly() || !selectedHasRenderable() ||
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
    if (ids.isEmpty() || row == byId.cend() || draft || source->isReadOnly() || !selectedHasRenderable() ||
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
                    object.kind == "circumcircle" || object.kind == "triangle" || object.kind == "closedpath" || object.kind=="region")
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
            if (key == "fill") return object.kind=="region"?"#d9e6fb":"none";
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


namespace {
bool decimal(const QString &text, double &value) {
    static const QRegularExpression pattern(R"(^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$)");
    bool ok = false;
    value = text.trimmed().toDouble(&ok);
    return ok && std::isfinite(value) && pattern.match(text.trimmed()).hasMatch();
}

QString exactNumber(double v) {
    char buffer[64];
    const auto result = std::to_chars(buffer, buffer + sizeof(buffer), v);
    return result.ec == std::errc() ? QString::fromLatin1(buffer, result.ptr - buffer) : QString::number(v, 'g', 17);
}

bool curveKind(const QString &kind) {
    return kind == "plot" || kind == "parametric" || kind == "polar" || kind == "conic" || kind == "implicit";
}
}

void Inspector::buildNumericalControls(QVBoxLayout *side) {
    // The thumb must keep its mouse grab while a preview request is in flight.
    // Ordinary properties and source still follow the session's busy state.
    numericalControls = new QWidget;
    auto *layout = new QVBoxLayout(numericalControls);
    layout->setContentsMargins(12, 0, 12, 10);
    layout->setSpacing(6);
    sliderControls = new QWidget;
    auto *sliderLayout = new QVBoxLayout(sliderControls);
    sliderLayout->setContentsMargins(0, 0, 0, 0);
    sliderBounds = new QLabel;
    sliderBounds->setObjectName("sliderBounds");
    sliderBounds->setWordWrap(true);
    sliderLayout->addWidget(sliderBounds);
    sliderThumb = new QSlider(Qt::Horizontal);
    sliderThumb->setObjectName("sliderThumb");
    sliderLayout->addWidget(sliderThumb);
    auto *row = new QHBoxLayout;
    sliderExact = new QLineEdit;
    sliderExact->setObjectName("sliderExact");
    sliderApply = new QPushButton;
    sliderApply->setObjectName("sliderApply");
    row->addWidget(sliderExact, 1);
    row->addWidget(sliderApply);
    sliderLayout->addLayout(row);
    layout->addWidget(sliderControls);
    curveExpression = new QLabel;
    curveExpression->setObjectName("curveExpression");
    curveExpression->setTextFormat(Qt::PlainText);
    curveExpression->setWordWrap(true);
    curveExpression->setMaximumHeight(76);
    curveExpression->setTextInteractionFlags(Qt::TextSelectableByMouse);
    layout->addWidget(curveExpression);
    curveEditButton = new QPushButton;
    curveEditButton->setObjectName("curveEdit");
    layout->addWidget(curveEditButton);
    expressionEditButton = new QPushButton;
    expressionEditButton->setObjectName("expressionEdit");
    layout->addWidget(expressionEditButton);
    numericalControls->hide();
    side->addWidget(numericalControls);
    retranslateNumerical();

    auto applyExact = [this] {
        const auto id = selectedId();
        const auto row = byId.constFind(id);
        double value = 0.;
        if (busy || draft || selectedIds().size() != 1 || row == byId.cend() ||
            row->kind != "slider" || row->locked)
            return;
        if (!decimal(sliderExact->text(), value) || value < sliderMinimum || value > sliderMaximum) {
            updateSliderHint(true);
            return;
        }
        updateSliderHint();
        if (value != sliderCommitted)
            emit editRequested({{"op", "setSlider"}, {"name", nameOf(id)}, {"value", value}});
        else sliderExact->setText(exactNumber(sliderCommitted));
    };
    connect(sliderExact, &QLineEdit::returnPressed, this, applyExact);
    connect(sliderExact, &QLineEdit::textEdited, this, [this] { updateSliderHint(); });
    connect(sliderApply, &QPushButton::clicked, this, applyExact);
    connect(curveEditButton, &QPushButton::clicked, this, &Inspector::editCurve);
    connect(expressionEditButton, &QPushButton::clicked, this, &Inspector::editExpression);
    connect(sliderThumb, &QSlider::sliderPressed, this, [this] {
        if (busy || draft || !sliderThumb->isEnabled() || selectedIds().size() != 1)
            return;
        sliderGesture = selectedId();
        sliderStartPosition = sliderThumb->value();
        sliderPreviewSent = false;
        qApp->installEventFilter(this);
        updateNumericalEnabled();
    });
    connect(sliderThumb, &QSlider::valueChanged, this, [this](int position) {
        const auto value = sliderValueAt(position);
        if (sliderGesture) {
            if (position == sliderStartPosition && !sliderPreviewSent)
                return;
            sliderExact->setText(exactNumber(value));
            sliderPreviewSent = true;
            emit sliderMoved({{"op", "setSlider"}, {"name", nameOf(sliderGesture)}, {"value", value}}, true);
        } else if (!busy && !draft && sliderThumb->isEnabled() && value != sliderCommitted) {
            emit editRequested({{"op", "setSlider"}, {"name", nameOf(selectedId())}, {"value", value}});
        }
    });
    connect(sliderThumb, &QSlider::sliderReleased, this, [this] {
        if (!sliderGesture)
            return;
        const auto target = nameOf(std::exchange(sliderGesture, 0));
        const bool preview = std::exchange(sliderPreviewSent, false);
        qApp->removeEventFilter(this);
        if (preview) {
            if (sliderThumb->value() == sliderStartPosition)
                emit sliderCancelled();
            else
                emit sliderMoved({{"op", "setSlider"}, {"name", target},
                                  {"value", sliderValueAt(sliderThumb->value())}}, false);
        }
        if (preview && busy) updateNumericalEnabled();
        else updateNumericalControls();
    });
}

void Inspector::retranslateNumerical() {
    sliderThumb->setAccessibleName(tr("Slider value"));
    sliderExact->setAccessibleName(tr("Exact slider value"));
    sliderApply->setText(tr("Set value"));
    curveEditButton->setText(tr("Edit curve…"));
    expressionEditButton->setText(tr("Edit expression…"));
}

void Inspector::updateSliderHint(bool invalid) {
    const auto message = invalid
        ? tr("Enter a finite value between %1 and %2.").arg(exactNumber(sliderMinimum), exactNumber(sliderMaximum))
        : tr("Range: %1 to %2 · Step: %3").arg(exactNumber(sliderMinimum), exactNumber(sliderMaximum), exactNumber(sliderStep));
    sliderBounds->setText(message);
    sliderBounds->setToolTip(message);
    sliderExact->setToolTip(message);
    Theme::setTone(sliderBounds, invalid ? "error" : "muted");
    Theme::setTone(sliderExact, invalid ? "error" : QString());
}


double Inspector::sliderValueAt(int position) const {
    if (position <= 0) return sliderMinimum;
    if (position >= sliderThumb->maximum()) return sliderMaximum;
    const double spanSteps = (sliderMaximum - sliderMinimum) / sliderStep;
    if (std::isfinite(spanSteps) && spanSteps <= 10000.)
        return std::clamp(std::fma(double(position), sliderStep, sliderMinimum), sliderMinimum, sliderMaximum);
    const double raw = std::lerp(sliderMinimum, sliderMaximum,
                                 double(position) / sliderThumb->maximum());
    // Use the declared step when representable; a huge count must not overflow
    // the integer widget or force the exact field onto a coarse grid.
    const double count = (raw - sliderMinimum) / sliderStep;
    const double quantized = std::isfinite(count)
        ? std::fma(std::round(count), sliderStep, sliderMinimum) : raw;
    return std::clamp(std::isfinite(quantized) ? quantized : raw, sliderMinimum, sliderMaximum);
}

void Inspector::updateNumericalEnabled() {
    if (!numericalControls) return;
    const auto row = byId.constFind(selectedId());
    const bool editable = !draft && row != byId.cend() && selectedIds().size() == 1 && !row->locked;
    sliderThumb->setEnabled(editable && (!busy || sliderGesture != 0));
    sliderExact->setEnabled(editable && !busy && !sliderGesture);
    sliderApply->setEnabled(editable && !busy && !sliderGesture);
    curveEditButton->setEnabled(editable && !busy);
    expressionEditButton->setEnabled(editable && !busy);
}

void Inspector::updateNumericalControls() {
    if (!numericalControls) return;
    const auto row = byId.constFind(selectedId());
    const bool single = row != byId.cend() && selectedIds().size() == 1 && !propertyDetails->isHidden();
    const bool slider = single && row->kind == "slider";
    const bool curve = single && curveKind(row->kind);
    const bool path = single && (row->kind=="path" || row->kind=="closedpath");
    const bool region=single&&row->kind=="region";
    const bool operation=single&&row->numerical["curveOperationInfo"].isObject();
    const bool linked = single && row->kind == "curvelabel";
    const bool scalar = single && row->kind == "scalar" && row->numerical["expression"].isString();
    const bool point = single && row->kind == "expressionpoint";
    const bool getter = single && row->kind == "geometryvalue";
    const bool function = single && row->kind == "function";
    if (sliderGesture && !slider)
        cancelSliderDrag();
    sliderControls->setVisible(slider);
    curveExpression->setVisible(curve || path || region || operation || linked || scalar || point || getter || function);
    curveEditButton->setVisible(curve || path || region || operation);
    curveEditButton->setText(operation?tr("Edit curve operation…"):region?tr("Edit region…"):path ? tr("Edit path…") : tr("Edit curve…"));
    expressionEditButton->setVisible(scalar || point || function);
    numericalControls->setVisible(slider || curve || path || region || operation || linked || scalar || point || getter || function);
    updatePropertyBudget();
    if (slider && !sliderGesture) {
        const auto limits = row->numerical["slider"].toObject();
        sliderMinimum = limits["min"].toDouble();
        sliderMaximum = limits["max"].toDouble(1.);
        sliderStep = limits["step"].toDouble(1.);
        sliderCommitted = row->numerical["value"].toDouble();
        const double count = (sliderMaximum - sliderMinimum) / sliderStep;
        const int ticks = !std::isfinite(count) || count >= 10000. ? 10000 : std::max(1, int(std::ceil(count)));
        const QSignalBlocker block(sliderThumb);
        sliderThumb->setRange(0, ticks);
        // Invert the actual step lattice, including a potentially shorter
        // final interval; e.g. 0, .3, .6, .9, 1 must show .9 at tick 3.
        int lo = 0, hi = ticks;
        while (hi - lo > 1) {
            const int mid = lo + (hi - lo) / 2;
            if (sliderValueAt(mid) < sliderCommitted) lo = mid;
            else hi = mid;
        }
        auto distance = [this](int position) {
            const double target = sliderValueAt(position);
            const double difference = std::abs(sliderCommitted - target);
            return std::isfinite(difference) ? difference :
                std::abs(sliderCommitted / 2. - target / 2.) * 2.;
        };
        sliderThumb->setValue(distance(lo) <= distance(hi) ? lo : hi);
        sliderExact->setText(exactNumber(sliderCommitted));
        updateSliderHint();
    }
    if (path || region || operation) {
        const auto text=row->numerical[operation?"curveOperationInfo":region?"regionInfo":"pathInfo"].toObject()["definition"].toString();
        curveExpression->setText(text.size()>220?text.left(220)+QStringLiteral("…"):text);
        curveExpression->setToolTip(text);
    }
    if (curve || linked) {
        auto curveData = row->numerical[curve ? "plot" : "curveLabel"].toObject();
        if (linked) {
            const auto dependency = byId.constFind(curveData["curveId"].toInteger());
            if (dependency != byId.cend()) curveData = dependency->numerical["plot"].toObject();
        }
        QStringList expressions;
        for (const auto &entry : curveData["expressions"].toArray()) expressions << entry.toString();
        const auto latex = curveData["latex"].toString();
        const auto form = curveData["form"].toString();
        QStringList details;
        const auto fieldInfo = PlaneCurveFields::fields(form);
        if (!fieldInfo.isEmpty() && fieldInfo.size() == expressions.size())
            for (int i=0;i<expressions.size();++i)
                details << fieldInfo[i].label + ": " + expressions[i];
        const auto text = !details.isEmpty() ? details.join("\n") : expressions.isEmpty() ? latex : expressions.join("\n");
        curveExpression->setText(text.size() > 220 ? text.left(220) + QStringLiteral("…") : text);
        curveExpression->setToolTip(text + (latex.isEmpty() ? QString() : "\n" + latex));
    }
    if (scalar || point || getter || function) {
        QString text;
        if (point) {
            const auto expressions = row->numerical["pointExpression"].toObject()["expressions"].toArray();
            if (expressions.size() == 2)
                text = QString("x = %1\ny = %2").arg(expressions[0].toString(), expressions[1].toString());
        } else if (getter) {
            const auto info = row->numerical["geometryValue"].toObject();
            text = QString("%1(%2)").arg(info["accessor"].toString(), nameOf(info["target"].toInteger()));
        } else if (function) {
            const auto definition = row->numerical["function"].toObject();
            text = QString("%1(%2) = %3").arg(nameOf(selectedId()), definition["parameter"].toString(),
                                              definition["expression"].toString());
            if (!definition["defined"].toBool(true)) text += "\n" + tr("Undefined inputs");
        } else text = row->numerical["expression"].toString();
        curveExpression->setText(text.size() > 220 ? text.left(220) + QStringLiteral("…") : text);
        curveExpression->setToolTip(text);
    }
    updateNumericalEnabled();
}

void Inspector::cancelSliderDrag() {
    if (!sliderGesture) return;
    sliderGesture = 0;
    const bool preview = std::exchange(sliderPreviewSent, false);
    qApp->removeEventFilter(this);
    {
        const QSignalBlocker block(sliderThumb);
        sliderThumb->setSliderDown(false);
    }
    if (preview)
        emit sliderCancelled();
    updateNumericalControls();
}

bool Inspector::sliderEvent(QObject *watched, QEvent *event) {
    // Consume Escape locally before any window/canvas shortcut or QLineEdit
    // handling. A rejected value is just a draft of this field.
    if (watched == sliderExact && !sliderGesture &&
        (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress)) {
        const auto *key = static_cast<QKeyEvent *>(event);
        if (key->key() == Qt::Key_Escape) {
            event->accept();
            if (event->type() == QEvent::KeyPress) {
                sliderExact->setText(exactNumber(sliderCommitted));
                updateSliderHint();
            }
            return true;
        }
    }
    if (!sliderGesture) return false;
    if (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress) {
        const auto *key = static_cast<QKeyEvent *>(event);
        if (key->key() == Qt::Key_Escape) {
            event->accept();
            if (event->type() == QEvent::KeyPress) cancelSliderDrag();
            return true;
        }
    }
    if ((watched == sliderThumb && (event->type() == QEvent::UngrabMouse || event->type() == QEvent::Hide)) ||
        (watched == window() && event->type() == QEvent::WindowDeactivate) ||
        (event->type() == QEvent::ApplicationStateChange && qApp->applicationState() != Qt::ApplicationActive))
        cancelSliderDrag();
    return false;
}

void Inspector::editPath() {
    const auto row=byId.constFind(selectedId());
    if(busy || draft || selectedIds().size()!=1 || row==byId.cend() || row->locked) return;
    const auto target=nameOf(selectedId());
    const auto info=row->numerical["pathInfo"].toObject();
    const auto ids=info["pointIds"].toArray();
    const auto segments=info["segments"].toArray();
    if(ids.isEmpty() || segments.isEmpty()) return;
    const auto names=pointNames();
    if(names.isEmpty()) return;
    auto *dialog=new QDialog(this);
    dialog->setObjectName("pathEditDialog");
    dialog->setWindowTitle(tr("Edit path…"));
    auto *layout=new QVBoxLayout(dialog);
    auto *form=new QFormLayout;
    // One shared list model: a dense document must not duplicate thousands
    // of point names in every segment combo box.
    auto *pointModel=new QStringListModel(names,dialog);
    auto pointChoice=[pointModel](const QString &initial) {
        auto *box=new QComboBox;
        box->setModel(pointModel);
        box->setEditable(true);
        box->setInsertPolicy(QComboBox::NoInsert);
        if(!initial.isEmpty()) box->setCurrentText(initial);
        return box;
    };
    auto *start=pointChoice(nameOf(ids[0].toInteger()));
    start->setObjectName("pathStart");
    form->addRow(tr("Start point"),start);
    auto *closed=new QCheckBox(tr("Close contour"));
    closed->setObjectName("pathClosed");
    closed->setChecked(info["closed"].toBool());
    form->addRow(closed);
    layout->addLayout(form);
    auto *hint=new QLabel(tr("Line: endpoint. Quadratic: control, endpoint. Cubic: control 1, control 2, endpoint."));
    hint->setWordWrap(true);
    layout->addWidget(hint);
    auto *table=new QTableWidget(0,4);
    table->setObjectName("pathSegments");
    table->setHorizontalHeaderLabels({tr("Segment"),tr("Point 1"),tr("Point 2"),tr("Point 3")});
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    table->verticalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->setSelectionMode(QAbstractItemView::SingleSelection);
    auto addRow=[table,pointChoice,this](const QString &verb,const QStringList &initial) {
        if(table->rowCount()>=256) return;
        const int row=table->rowCount();
        table->insertRow(row);
        auto *kind=new QComboBox;
        kind->addItem(tr("Line"),"line");
        kind->addItem(tr("Quadratic Bezier"),"quad");
        kind->addItem(tr("Cubic Bezier"),"cubic");
        kind->setCurrentIndex(qMax(0,kind->findData(verb)));
        table->setCellWidget(row,0,kind);
        QList<QComboBox*> points;
        for(int i=0;i<3;++i){
            auto *choice=pointChoice(initial.value(i));
            points.append(choice);table->setCellWidget(row,i+1,choice);
        }
        auto enable=[kind,points] {
            for(int i=0;i<3;++i) points[i]->setEnabled(i<=kind->currentIndex());
        };
        connect(kind,&QComboBox::currentIndexChanged,kind,enable);
        enable();
        table->selectRow(row);
    };
    qsizetype index=1;
    for(const auto &entry:segments) {
        const auto verb=entry.toString();
        const int count=verb=="line"?1:verb=="quad"?2:3;
        QStringList points;
        for(int i=0;i<count && index<ids.size();++i) points<<nameOf(ids[index++].toInteger());
        addRow(verb,points);
    }
    layout->addWidget(table,1);
    auto *actions=new QHBoxLayout;
    auto *add=new QPushButton(tr("Add segment"));
    add->setObjectName("pathAddSegment");
    auto *remove=new QPushButton(tr("Remove segment"));
    remove->setObjectName("pathRemoveSegment");
    actions->addWidget(add);actions->addWidget(remove);actions->addStretch();
    layout->addLayout(actions);
    connect(add,&QPushButton::clicked,dialog,[addRow]{addRow("line",{});});
    connect(remove,&QPushButton::clicked,dialog,[table]{
        if(table->rowCount()>1 && table->currentRow()>=0) table->removeRow(table->currentRow());
    });
    auto *error=new QLabel;
    error->setObjectName("pathError");error->setWordWrap(true);Theme::setTone(error,"error");layout->addWidget(error);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel);
    buttons->button(QDialogButtonBox::Ok)->setObjectName("pathApply");
    buttons->button(QDialogButtonBox::Ok)->setProperty("uiRole","primary");
    layout->addWidget(buttons);
    connect(buttons,&QDialogButtonBox::rejected,dialog,&QDialog::reject);
    connect(buttons,&QDialogButtonBox::accepted,this,[this,dialog,start,closed,table,target,error]{
        QStringList args{start->currentText()};
        for(int row=0;row<table->rowCount();++row) {
            const auto *kind=qobject_cast<QComboBox*>(table->cellWidget(row,0));
            QStringList refs;
            for(int i=0;i<=kind->currentIndex();++i) refs<<qobject_cast<QComboBox*>(table->cellWidget(row,i+1))->currentText();
            args<<kind->currentData().toString()+"("+refs.join(", ")+")";
        }
        if(closed->isChecked()) args<<"close";
        const QPointer<QDialog> guard(dialog);
        dialog->setEnabled(false);
        emit expressionEditRequested({{"op","setPath"},{"name",target},{"definition","path("+args.join(", ")+")"}},
            [guard,error](bool ok){
                if(!guard) return;
                guard->setEnabled(true);
                if(ok) guard->accept(); else error->setText(tr("The path was rejected. Check point references and fill settings."));
            });
    });
    dialog->resize(560,400);
    openInput(dialog);
}


void Inspector::editRegion(){
    const auto row=byId.constFind(selectedId());
    if(busy||draft||selectedIds().size()!=1||row==byId.cend()||row->locked)return;
    const auto regionName=nameOf(selectedId());
    auto boundaries=regionBoundaryNames();boundaries.removeAll(regionName);
    auto *dialog=new QDialog(this);dialog->setObjectName("regionEditDialog");dialog->setWindowTitle(tr("Edit region…"));
    auto *layout=new QVBoxLayout(dialog);
    auto *input=new RegionInput(boundaries,coordinateSystems().keys(),valueNames(),functionNames(),false);
    input->initialize(row->numerical["regionInfo"].toObject()["form"].toObject());
    auto *scroll=new QScrollArea;scroll->setWidgetResizable(true);scroll->setFrameShape(QFrame::NoFrame);scroll->setWidget(input);layout->addWidget(scroll,1);
    auto *error=new QLabel;error->setObjectName("regionError");error->setWordWrap(true);Theme::setTone(error,"error");layout->addWidget(error);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel);
    buttons->button(QDialogButtonBox::Ok)->setObjectName("regionApply");
    buttons->button(QDialogButtonBox::Ok)->setProperty("uiRole","primary");layout->addWidget(buttons);
    connect(buttons,&QDialogButtonBox::rejected,dialog,&QDialog::reject);
    connect(buttons,&QDialogButtonBox::accepted,this,[this,dialog,input,error,regionName]{
        QString message;const auto definition=input->definition(input->coordinate->currentData().toString(),message);
        if(!message.isEmpty()){error->setText(message);return;}
        const QPointer<QDialog> guard(dialog);
        dialog->setEnabled(false);
        emit expressionEditRequested({{"op","setRegion"},{"name",regionName},{"definition",definition}},[guard,error](bool ok){
            if(!guard)return;guard->setEnabled(true);
            if(ok)guard->accept();else error->setText(tr("The region was rejected. Check the operands and expression."));
        });
    });
    dialog->resize(500,420);openInput(dialog);
}

void Inspector::editCurveOperation(){
    const auto row=byId.constFind(selectedId());
    if(busy||draft||selectedIds().size()!=1||row==byId.cend()||row->locked)return;
    const auto target=nameOf(selectedId());
    auto curves=parameterCurveNames();curves.removeAll(target);
    auto points=pointNames();points.removeAll(target);
    auto *dialog=new QDialog(this);dialog->setObjectName("curveOperationEdit");dialog->setWindowTitle(tr("Edit curve operation…"));
    auto *layout=new QVBoxLayout(dialog);
    auto *input=new CurveOperationInput(curves,levelCurveNames(),points,sliderNames(),valueNames(),functionNames());
    input->initialize(row->numerical["curveOperationInfo"].toObject());
    layout->addWidget(input);
    auto *error=new QLabel;error->setWordWrap(true);Theme::setTone(error,"error");layout->addWidget(error);
    auto *buttons=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel);
    buttons->button(QDialogButtonBox::Ok)->setObjectName("curveOperationApply");buttons->button(QDialogButtonBox::Ok)->setProperty("uiRole","primary");layout->addWidget(buttons);
    connect(buttons,&QDialogButtonBox::rejected,dialog,&QDialog::reject);
    connect(buttons,&QDialogButtonBox::accepted,this,[this,dialog,input,error,target]{
        QString message;const auto definition=input->definition(message);
        if(!message.isEmpty()){error->setText(message);return;}
        const QPointer<QDialog> guard(dialog);dialog->setEnabled(false);
        emit expressionEditRequested({{"op","setCurveOperation"},{"name",target},{"definition",definition}},[guard,error](bool ok){
            if(!guard)return;guard->setEnabled(true);
            if(ok)guard->accept();else error->setText(tr("The curve operation was rejected. Check inputs and parameters."));
        });
    });
    dialog->resize(500,320);openInput(dialog);
}

void Inspector::editCurve() {
    const auto row = byId.constFind(selectedId());
    if(row!=byId.cend()&&row->numerical["curveOperationInfo"].isObject()){editCurveOperation();return;}
    if(row!=byId.cend()&&row->kind=="region"){editRegion();return;}
    if (row!=byId.cend() && (row->kind=="path" || row->kind=="closedpath")) { editPath(); return; }
    if (busy || draft || selectedIds().size() != 1 || row == byId.cend() ||
        row->locked || !curveKind(row->kind))
        return;
    const auto target = nameOf(selectedId());
    const auto kind = row->kind;
    const auto plot = row->numerical["plot"].toObject();
    const auto expressions = plot["expressions"].toArray();
    const auto domain = plot["domain"].toArray();
    const auto planeForm = plot["form"].toString(kind);
    const auto planeInfo = PlaneCurveFields::fields(planeForm);
    const bool plane = !planeInfo.isEmpty();
    if (plane ? expressions.size()!=planeInfo.size() : expressions.size() != (kind == "parametric" ? 2 : 1) || domain.size() != 2) return;
    auto *dialog = new QDialog(this);
    dialog->setObjectName("curveEditDialog");
    dialog->setWindowTitle(tr("Edit curve…"));
    auto *layout = new QVBoxLayout(dialog);
    auto *form = new QFormLayout;
    QList<QLineEdit *> fields;
    for (int i = 0; i < expressions.size(); ++i) {
        auto *field = new QLineEdit(expressions[i].toString());
        field->setObjectName(QString("curveExpression%1").arg(i));
        form->addRow(plane ? planeInfo[i].label : kind == "parametric" ? (i == 0 ? tr("x(t)") : tr("y(t)"))
                      : kind == "polar" ? tr("r(theta)") : tr("Function of x"), ExpressionInput::withValues(field, valueNames(), functionNames(), plane && kind=="conic" ? "0" : kind == "parametric" ? "t" : kind == "polar" ? "theta" : "x"));
        fields.append(field);
    }
    auto *minimum = new QLineEdit(plane ? QString() : exactNumber(domain[0].toDouble()), dialog);
    auto *maximum = new QLineEdit(plane ? QString() : exactNumber(domain[1].toDouble()), dialog);
    minimum->setObjectName("curveDomainMin");
    maximum->setObjectName("curveDomainMax");
    if (!plane) {
        form->addRow(tr("Domain minimum"), minimum);
        form->addRow(tr("Domain maximum"), maximum);
    } else {
        minimum->hide();maximum->hide();auto *hint=new QLabel(PlaneCurveFields::hint());hint->setWordWrap(true);form->addRow(hint);
    }
    if (plane) {
        auto *formWidget = new QWidget;
        formWidget->setLayout(form);
        auto *scroll = new QScrollArea;
        scroll->setWidgetResizable(true);
        scroll->setFrameShape(QFrame::NoFrame);
        scroll->setWidget(formWidget);
        layout->addWidget(scroll, 1);
    } else {
        layout->addLayout(form);
    }
    auto *preview = new MathPreview;
    preview->setObjectName("curveMathPreview");
    layout->addWidget(preview);
    auto *error = new QLabel;
    error->setObjectName("curveError");
    error->setWordWrap(true);
    Theme::setTone(error, "error");
    layout->addWidget(error);
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    buttons->button(QDialogButtonBox::Ok)->setObjectName("curveApply");
    buttons->button(QDialogButtonBox::Ok)->setProperty("uiRole", "primary");
    layout->addWidget(buttons);
    auto values = [fields] {
        QJsonArray result;
        for (auto *field : fields) result.append(field->text().trimmed());
        return result;
    };
    preview->observe(fields, [previewKind=plane ? planeForm : kind, target, values] {
        return QJsonObject{{"op", "curvePreview"}, {"kind", previewKind}, {"name", target},
                           {"expressions", values()}};
    }, [this](const QJsonObject &command, QLabel *target) {
        emit curvePreviewRequested(command, target);
    });
    connect(buttons, &QDialogButtonBox::rejected, dialog, &QDialog::reject);
    connect(buttons, &QDialogButtonBox::accepted, this, [this, dialog, minimum, maximum, target, values, error, preview, plane] {
        double lo = 0., hi = 0.;
        if (!plane && (!decimal(minimum->text(), lo) || !decimal(maximum->text(), hi) || !(lo < hi))) {
            error->setText(tr("Enter a finite, increasing domain."));
            return;
        }
        preview->cancel();
        dialog->setEnabled(false);
        const QPointer<QDialog> guard(dialog);
        QJsonObject command{{"op",plane ? "setPlaneCurve" : "setCurve"},{"name",target},{"expressions",values()}};
        if (!plane) command.insert("domain",QJsonArray{lo,hi});
        emit expressionEditRequested(command,
                                [guard, error, preview](bool ok) {
            if (!guard) return;
            guard->setEnabled(true);
            if (ok) guard->accept();
            else {
                error->setText(tr("The expression was rejected. Correct it and try again."));
                preview->schedule();
            }
        });
    });
    dialog->resize(plane ? 520 : 460, plane ? 430 : 300);
    openInput(dialog);
}


void Inspector::editExpression() {
    const auto row = byId.constFind(selectedId());
    if (busy || draft || selectedIds().size() != 1 || row == byId.cend() ||
        row->locked || (row->kind != "scalar" && row->kind != "expressionpoint" && row->kind != "function"))
        return;
    const auto target = nameOf(selectedId());
    const bool point = row->kind == "expressionpoint";
    const bool function = row->kind == "function";
    const auto expressions = point ? row->numerical["pointExpression"].toObject()["expressions"].toArray()
                                   : function ? QJsonArray{row->numerical["function"].toObject()["expression"]}
                                              : QJsonArray{row->numerical["expression"]};
    if (expressions.size() != (point ? 2 : 1)) return;
    auto references = valueNames();
    references.removeAll(target);
    auto functions = functionNames();
    if (function) functions.clear(); // Named calls belong in caller expressions.
    auto *dialog = new QDialog(this);
    dialog->setObjectName("expressionEditDialog");
    dialog->setWindowTitle(tr("Edit expression…"));
    auto *layout = new QVBoxLayout(dialog);
    auto *form = new QFormLayout;
    QList<QLineEdit *> fields;
    for (int i = 0; i < expressions.size(); ++i) {
        auto *field = new QLineEdit(expressions[i].toString());
        field->setObjectName(QString("numericExpression%1").arg(i));
        form->addRow(point ? (i == 0 ? tr("x expression") : tr("y expression")) : tr("Expression"),
                     ExpressionInput::withValues(field, references, functions, function ? "x" : "0"));
        fields.append(field);
    }
    layout->addLayout(form);
    MathPreview *preview = nullptr;
    if (function) {
        preview = new MathPreview;
        preview->setObjectName("functionEditMathPreview");
        layout->addWidget(preview);
        auto *field = fields.first();
        preview->observe({field}, [target, field] {
            return QJsonObject{{"op", "curvePreview"}, {"kind", "function"}, {"name", target},
                               {"expressions", QJsonArray{field->text().trimmed()}}};
        }, [this](const QJsonObject &command, QLabel *target) {
            emit curvePreviewRequested(command, target);
        });
    }
    auto *error = new QLabel;
    error->setObjectName("expressionError");
    error->setWordWrap(true);
    Theme::setTone(error, "error");
    layout->addWidget(error);
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    buttons->button(QDialogButtonBox::Ok)->setObjectName("expressionApply");
    buttons->button(QDialogButtonBox::Ok)->setProperty("uiRole", "primary");
    layout->addWidget(buttons);
    connect(buttons, &QDialogButtonBox::rejected, dialog, &QDialog::reject);
    connect(buttons, &QDialogButtonBox::accepted, this, [this, dialog, target, point, function, fields, error, preview] {
        QJsonArray values;
        for (auto *field : fields) {
            const auto text = field->text().trimmed();
            if (text.isEmpty() || !SourceEditor::losslessInput(text) || text.contains('\n') || text.contains('\r')) {
                error->setText(tr("Enter a nonempty expression on one line."));
                return;
            }
            values.append(text);
        }
        if (preview) preview->cancel();
        dialog->setEnabled(false);
        const QPointer<QDialog> guard(dialog);
        const auto command = point
            ? QJsonObject{{"op", "setExpressionPoint"}, {"name", target}, {"expressions", values}}
            : QJsonObject{{"op", function ? "setFunction" : "setScalar"}, {"name", target}, {"expression", values.first()}};
        emit expressionEditRequested(command, [guard, error, preview](bool ok) {
            if (!guard) return;
            guard->setEnabled(true);
            if (ok) guard->accept();
            else {
                error->setText(tr("The expression was rejected. Correct it and try again."));
                if (preview) preview->schedule();
            }
        });
    });
    dialog->resize(490, 180);
    openInput(dialog);
}
