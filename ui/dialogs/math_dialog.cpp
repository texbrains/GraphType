#include "studio.h"
#include "theme.h"
#include "inspector.h"
#include "editor/source_editor.h"
#include "expression_input.h"
#include "math_preview.h"
#include "plane_curve_fields.h"
#include "region_input.h"
#include "curve_operation_input.h"

#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMap>
#include <QPushButton>
#include <QRegularExpression>
#include <QSet>
#include <QPointer>
#include <utility>
#include <functional>
#include <QScrollArea>
#include <QTabWidget>
#include <QVBoxLayout>
#include <cmath>

namespace {
QString nextName(const QString &base, const QSet<QString> &used) {
    auto name = base;
    for (int index = 2; used.contains(name); ++index)
        name = base + QString::number(index);
    return name;
}

QString number(double value) {
    // The source language is independent of Qt's active display locale.
    return QString::number(value, 'g', 17);
}

QLineEdit *field(const QString &id, const QString &value) {
    auto *edit = new QLineEdit(value);
    edit->setObjectName(id);
    return edit;
}

QLineEdit *numeric(const QString &id, double value) {
    auto *edit = field(id, number(value));
    edit->setToolTip(Studio::tr("Decimal or scientific notation, for example 1e-9."));
    return edit;
}

bool readNumber(const QLineEdit *edit, double &value) {
    // Enforce source-language numeric notation rather than accepting a locale
    // thousands separator (which would become an extra DSL argument).
    static const QRegularExpression literal(R"(^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$)");
    const auto text = edit->text().trimmed();
    bool ok = false;
    value = text.toDouble(&ok);
    return literal.match(text).hasMatch() && ok && std::isfinite(value);
}

QString literal(const QLineEdit *edit) {
    return edit->text().trimmed();
}

QWidget *pairRow(QWidget *first, QWidget *second) {
    auto *widget = new QWidget;
    auto *row = new QHBoxLayout(widget);
    row->setContentsMargins(0, 0, 0, 0);
    row->addWidget(first);
    row->addWidget(second);
    return widget;
}

QString checkName(const QString &name, QSet<QString> &used) {
    static const QRegularExpression valid("^[A-Za-z_][A-Za-z0-9_]{0,63}$");
    if (!valid.match(name).hasMatch())
        return Studio::tr("Use a name of 1–64 letters, digits or underscores, starting with a letter or underscore.");
    if (used.contains(name))
        return Studio::tr("The name %1 is already in use.").arg(name);
    used.insert(name);
    return {};
}

QString checkExpression(const QString &expression) {
    if (expression.trimmed().isEmpty())
        return Studio::tr("Enter an expression.");
    if (!SourceEditor::losslessInput(expression) || expression.contains('\n') || expression.contains('\r'))
        return Studio::tr("Enter the expression on one line.");
    return {};
}

struct CoordinateFields {
    QWidget *widget = new QWidget;
    QLineEdit *name, *originName;
    QComboBox *origin;
    QWidget *newOrigin;
    QLineEdit *originX, *originY, *xMin, *xMax, *yMin, *yMax, *scaleX, *scaleY;

    CoordinateFields(const QString &prefix, const QStringList &points, const QSet<QString> &used,
                     const QString &preferredOrigin) {
        auto *form = new QFormLayout(widget);
        form->setContentsMargins(0, 0, 0, 0);
        name = field(prefix + "Name", nextName("cs", used));
        form->addRow(Studio::tr("Coordinate system name"), name);
        origin = new QComboBox;
        origin->setObjectName(prefix + "Origin");
        for (const auto &point : points)
            origin->addItem(point, point);
        origin->addItem(Studio::tr("Create a new origin point"), QString());
        const int preferred = origin->findData(preferredOrigin);
        if (preferred >= 0 && !preferredOrigin.isEmpty())
            origin->setCurrentIndex(preferred);
        else {
            const int o = origin->findData("O");
            origin->setCurrentIndex(o >= 0 ? o : origin->count() - 1);
        }
        form->addRow(Studio::tr("Origin point"), origin);
        newOrigin = new QWidget;
        auto *originForm = new QFormLayout(newOrigin);
        originForm->setContentsMargins(0, 0, 0, 0);
        originName = field(prefix + "OriginName", nextName("O", used));
        originX = numeric(prefix + "OriginX", 0.);
        originY = numeric(prefix + "OriginY", 0.);
        originX->setAccessibleName(Studio::tr("Origin x"));
        originY->setAccessibleName(Studio::tr("Origin y"));
        originForm->addRow(Studio::tr("New point name"), originName);
        originForm->addRow(Studio::tr("Origin (x, y)"), pairRow(originX, originY));
        form->addRow(newOrigin);
        auto updateOrigin = [combo = origin, section = newOrigin] {
            section->setVisible(combo->currentData().toString().isEmpty());
        };
        QObject::connect(origin, &QComboBox::currentIndexChanged, widget, updateOrigin);
        updateOrigin();
        xMin = numeric(prefix + "XMin", -6.);
        xMax = numeric(prefix + "XMax", 6.);
        yMin = numeric(prefix + "YMin", -4.);
        yMax = numeric(prefix + "YMax", 4.);
        xMin->setAccessibleName(Studio::tr("Minimum x"));
        xMax->setAccessibleName(Studio::tr("Maximum x"));
        yMin->setAccessibleName(Studio::tr("Minimum y"));
        yMax->setAccessibleName(Studio::tr("Maximum y"));
        form->addRow(Studio::tr("x range (min, max)"), pairRow(xMin, xMax));
        form->addRow(Studio::tr("y range (min, max)"), pairRow(yMin, yMax));
        scaleX = numeric(prefix + "XScale", 1.);
        scaleY = numeric(prefix + "YScale", 1.);
        scaleX->setAccessibleName(Studio::tr("World units per x unit"));
        scaleY->setAccessibleName(Studio::tr("World units per y unit"));
        form->addRow(Studio::tr("World units per x, y"), pairRow(scaleX, scaleY));
    }

    QString build(QStringList &declarations, QString &coordinate, QSet<QString> &used) const {
        coordinate = name->text().trimmed();
        if (auto error = checkName(coordinate, used); !error.isEmpty())
            return error;
        double xmin, xmax, ymin, ymax, sx, sy;
        if (!readNumber(xMin, xmin) || !readNumber(xMax, xmax) || !readNumber(yMin, ymin)
            || !readNumber(yMax, ymax) || !readNumber(scaleX, sx) || !readNumber(scaleY, sy))
            return Studio::tr("Enter finite numbers in decimal or scientific notation.");
        if (!(xmin < xmax && ymin < ymax))
            return Studio::tr("Coordinate ranges must increase.");
        if (!(sx > 0. && sy > 0.))
            return Studio::tr("Coordinate scales must be positive.");
        auto originPoint = origin->currentData().toString();
        if (originPoint.isEmpty()) {
            originPoint = originName->text().trimmed();
            if (auto error = checkName(originPoint, used); !error.isEmpty())
                return error;
            double x, y;
            if (!readNumber(originX, x) || !readNumber(originY, y))
                return Studio::tr("Enter finite numbers in decimal or scientific notation.");
            if (std::abs(x) > 10000. || std::abs(y) > 10000.)
                return Studio::tr("Origin coordinates must be between -10000 and 10000.");
            declarations << QString("%1 = (%2, %3)").arg(originPoint, literal(originX), literal(originY));
        }
        declarations << QString("%1 = coords(%2, %3, %4, %5, %6, %7, %8)")
            .arg(coordinate, originPoint, literal(xMin), literal(xMax),
                 literal(yMin), literal(yMax), literal(scaleX), literal(scaleY));
        return {};
    }
};

class MathDialog final : public QDialog {
public:
    MathDialog(QWidget *parent, const QSet<QString> &used, const QStringList &points, const QStringList &freePoints,
               const QMap<QString, QJsonObject> &systems, const QStringList &curves, const QStringList &boundaries, const QStringList &paramCurves,const QStringList &levelCurves,const QStringList &sliders,const QString &selected,
               const QMap<QString, QStringList> &queries, const QStringList &values, const QStringList &functions,
               std::function<void(const QJsonObject &, QLabel *)> previewRequest)
        : QDialog(parent), existing(used), coordinates("coords", freePoints, used, selected),
          plotCoordinates("plotCoords", freePoints, used, selected), regionCoordinates("regionCoords",freePoints,used,selected) {
        setObjectName("mathDialog");
        setWindowTitle(Studio::tr("Math objects"));
        auto *layout = new QVBoxLayout(this);
        auto *hint = new QLabel(Studio::tr("Create editable numerical objects. Expressions use the drawing source language."));
        hint->setWordWrap(true);
        layout->addWidget(hint);
        tabs = new QTabWidget;
        tabs->setObjectName("mathTabs");
        auto *scalarPage = new QWidget;
        auto *scalarForm = new QFormLayout(scalarPage);
        scalarName = field("scalarName", nextName("a", used));
        scalarExpression = field("scalarExpression", "2+3");
        scalarForm->addRow(Studio::tr("Scalar name"), scalarName);
        scalarForm->addRow(Studio::tr("Expression"), ExpressionInput::withValues(scalarExpression, values, functions));
        tabs->addTab(scalarPage, Studio::tr("Scalar"));
        tabs->addTab(coordinates.widget, Studio::tr("Coordinates"));

        auto *plotPage = new QWidget;
        auto *plotForm = new QFormLayout(plotPage);
        curveType = new QComboBox;
        curveType->setObjectName("curveType");
        curveType->addItem(Studio::tr("Function plot"), "plot");
        curveType->addItem(Studio::tr("Parametric curve"), "parametric");
        curveType->addItem(Studio::tr("Polar curve"), "polar");
        curveType->insertSeparator(curveType->count());
        curveType->addItem(Studio::tr("General conic"), "conic");
        curveType->addItem(Studio::tr("Ellipse"), "ellipse");
        curveType->addItem(Studio::tr("Hyperbola"), "hyperbola");
        curveType->addItem(Studio::tr("Parabola"), "parabola");
        curveType->addItem(Studio::tr("Implicit curve"), "implicit");
        plotForm->addRow(Studio::tr("Curve type"), curveType);
        plotName = field("plotName", nextName("f", used));
        plotForm->addRow(Studio::tr("Plot name"), plotName);
        plotCoordinate = new QComboBox;
        plotCoordinate->setObjectName("plotCoordinate");
        for (auto it = systems.cbegin(); it != systems.cend(); ++it)
            plotCoordinate->addItem(it.key(), it.key());
        plotCoordinate->addItem(Studio::tr("Create a coordinate system"), QString());
        const int preferred = plotCoordinate->findData(selected);
        if (!selected.isEmpty() && preferred >= 0)
            plotCoordinate->setCurrentIndex(preferred);
        plotForm->addRow(Studio::tr("Coordinate system"), plotCoordinate);
        auto *newSystem = new QGroupBox(Studio::tr("New coordinate system"));
        auto *group = new QVBoxLayout(newSystem);
        group->addWidget(plotCoordinates.widget);
        plotForm->addRow(newSystem);
        plotExpression = field("plotExpression", "sin(x)");
        plotExpression->setPlaceholderText("a*sin(x)");
        auto *plotExpressionRow = ExpressionInput::withValues(plotExpression, values, functions, "x");
        plotForm->addRow(Studio::tr("Function of x"), plotExpressionRow);
        plotExpressionLabel = qobject_cast<QLabel *>(plotForm->labelForField(plotExpressionRow));
        secondExpression = field("curveSecondExpression", "sin(t)");
        auto *secondExpressionRow = ExpressionInput::withValues(secondExpression, values, functions, "t");
        plotForm->addRow(Studio::tr("y(t)"), secondExpressionRow);
        secondExpressionLabel = qobject_cast<QLabel *>(plotForm->labelForField(secondExpressionRow));
        domainMin = numeric("plotDomainMin", -6.);
        domainMax = numeric("plotDomainMax", 6.);
        domainMin->setAccessibleName(Studio::tr("Domain minimum"));
        domainMax->setAccessibleName(Studio::tr("Domain maximum"));
        auto *domainRow = pairRow(domainMin, domainMax);
        plotForm->addRow(Studio::tr("Domain (min, max)"), domainRow);
        auto *domainLabel = plotForm->labelForField(domainRow);
        auto *planePage = new QWidget;
        auto *planeForm = new QFormLayout(planePage);
        planeForm->setContentsMargins(0,0,0,0);
        QList<QLabel *> planeLabels;
        QList<QWidget *> planeRows;
        for (int i=0;i<6;++i) {
            auto *expression = field(QString("planeExpression%1").arg(i), {});
            auto *label = new QLabel;
            auto *row = ExpressionInput::withValues(expression, values, functions, "0");
            planeForm->addRow(label,row);
            planeLabels.append(label);planeRows.append(row);planeExpressions.append(expression);
        }
        auto *planeHint = new QLabel(PlaneCurveFields::hint());
        planeHint->setWordWrap(true);
        planeForm->addRow(planeHint);
        plotForm->addRow(planePage);
        auto systemChanged = [this, newSystem, systems] {
            const auto name = plotCoordinate->currentData().toString();
            newSystem->setVisible(name.isEmpty());
            const auto range = systems.value(name)["xRange"].toArray();
            if (curveType->currentData().toString() != "plot") return;
            domainMin->setText(range.size() == 2 ? number(range[0].toDouble()) : plotCoordinates.xMin->text());
            domainMax->setText(range.size() == 2 ? number(range[1].toDouble()) : plotCoordinates.xMax->text());
        };
        connect(plotCoordinate, &QComboBox::currentIndexChanged, this, systemChanged);
        connect(plotCoordinates.xMin, &QLineEdit::textChanged, this, [this](const QString &value) {
            if (curveType->currentData().toString() == "plot") domainMin->setText(value);
        });
        connect(plotCoordinates.xMax, &QLineEdit::textChanged, this, [this](const QString &value) {
            if (curveType->currentData().toString() == "plot") domainMax->setText(value);
        });
        auto *previewTarget = new MathPreview;
        previewTarget->setObjectName("mathCurvePreview");
        plotForm->addRow(previewTarget);
        auto typeChanged = [this, systemChanged, used, secondExpressionRow, plotExpressionRow, domainRow, domainLabel, planePage, planeRows, planeLabels] {
            const auto kind = curveType->currentData().toString();
            const bool parametric = kind == "parametric";
            const bool polar = kind == "polar";
            const bool plane = PlaneCurveFields::isPlane(kind);
            const bool function = !parametric && !polar && !plane;
            plotExpressionRow->setVisible(!plane);
            plotExpressionLabel->setVisible(!plane);
            domainRow->setVisible(!plane);
            domainLabel->setVisible(!plane);
            planePage->setVisible(plane);
            const auto info = PlaneCurveFields::fields(kind);
            for (int i=0;i<planeExpressions.size();++i) {
                const bool show=i<info.size();
                planeRows[i]->setVisible(show);planeLabels[i]->setVisible(show);
                if (show) {
                    planeLabels[i]->setText(info[i].label);
                    planeExpressions[i]->setAccessibleName(info[i].label);
                    planeExpressions[i]->setText(info[i].initial);
                    ExpressionInput::setFunctionArgument(planeExpressions[i], kind=="implicit" ? "x" : "0");
                }
            }
            if (plane) {
                plotName->setText(nextName(kind=="implicit" ? "g" : "c",used));
                secondExpressionRow->hide();secondExpressionLabel->hide();
                return;
            }
            plotName->setText(nextName(function ? "f" : parametric ? "c" : "r", used));
            plotExpression->setText(function ? "sin(x)" : parametric ? "cos(t)" : "1+cos(theta)");
            plotExpression->setPlaceholderText(function ? "a*sin(x)" : parametric ? "a*cos(t)" : "a*cos(theta)");
            plotExpressionLabel->setText(function ? Studio::tr("Function of x") :
                                         parametric ? Studio::tr("x(t)") : Studio::tr("r(theta)"));
            ExpressionInput::setFunctionArgument(plotExpression, function ? "x" : parametric ? "t" : "theta");
            secondExpressionRow->setVisible(parametric);
            secondExpressionLabel->setVisible(parametric);
            if (function) systemChanged();
            else {
                domainMin->setText("0");
                domainMax->setText("6.283185307179586");
            }
        };
        connect(curveType, &QComboBox::currentIndexChanged, this, typeChanged);
        QList<QLineEdit *> observed{plotExpression,secondExpression,plotName};
        observed.append(planeExpressions);
        previewTarget->observe(observed, [this] {
            const auto kind=curveType->currentData().toString();
            QJsonArray expressions;
            if (PlaneCurveFields::isPlane(kind)) {
                const auto count=PlaneCurveFields::fields(kind).size();
                for (int i=0;i<count;++i) expressions.append(planeExpressions[i]->text().trimmed());
            } else {
                expressions.append(plotExpression->text().trimmed());
                if (kind=="parametric") expressions.append(secondExpression->text().trimmed());
            }
            return QJsonObject{{"op", "curvePreview"}, {"kind", curveType->currentData().toString()},
                               {"name", plotName->text().trimmed()}, {"expressions", expressions}};
        }, previewRequest);
        connect(curveType, &QComboBox::currentIndexChanged, previewTarget, &MathPreview::schedule);
        typeChanged();
        auto *plotScroll = new QScrollArea;
        plotScroll->setWidgetResizable(true);
        plotScroll->setFrameShape(QFrame::NoFrame);
        plotScroll->setWidget(plotPage);
        tabs->addTab(plotScroll, Studio::tr("Curves"));
        auto *sliderPage = new QWidget;
        auto *sliderForm = new QFormLayout(sliderPage);
        sliderName = field("sliderName", nextName("a", used));
        sliderInitial = field("sliderInitial", "0.55");
        sliderMin = field("sliderMin", "0.2");
        sliderMax = field("sliderMax", "0.75");
        sliderStep = field("sliderStep", "0.005");
        sliderForm->addRow(Studio::tr("Slider name"), sliderName);
        sliderForm->addRow(Studio::tr("Initial value"), sliderInitial);
        sliderForm->addRow(Studio::tr("Minimum"), sliderMin);
        sliderForm->addRow(Studio::tr("Maximum"), sliderMax);
        sliderForm->addRow(Studio::tr("Step"), sliderStep);
        tabs->addTab(sliderPage, Studio::tr("Slider"));
        auto *labelPage = new QWidget;
        auto *labelForm = new QFormLayout(labelPage);
        labelName = field("curveLabelName", nextName("L", used));
        labelAnchor = new QComboBox;
        labelAnchor->setObjectName("curveLabelAnchor");
        for (const auto &point : points) labelAnchor->addItem(point, point);
        if (const int index = labelAnchor->findData(selected); index >= 0) labelAnchor->setCurrentIndex(index);
        labelCurve = new QComboBox;
        labelCurve->setObjectName("curveLabelCurve");
        for (const auto &curve : curves) labelCurve->addItem(curve, curve);
        if (const int index = labelCurve->findData(selected); index >= 0) labelCurve->setCurrentIndex(index);
        labelForm->addRow(Studio::tr("Label name"), labelName);
        labelForm->addRow(Studio::tr("Anchor point"), labelAnchor);
        labelForm->addRow(Studio::tr("Linked curve"), labelCurve);
        auto *labelHint = new QLabel(Studio::tr("The formula follows the linked curve expression automatically."));
        labelHint->setWordWrap(true);
        labelForm->addRow(labelHint);
        tabs->addTab(labelPage, Studio::tr("Expression label"));
        auto *geometryPage = new QWidget;
        auto *geometryForm = new QFormLayout(geometryPage);
        geometryName = field("geometryName", nextName("L", used));
        geometryTarget = new QComboBox;
        geometryTarget->setObjectName("geometryTarget");
        for (auto it = queries.cbegin(); it != queries.cend(); ++it)
            geometryTarget->addItem(it.key(), it.key());
        if (const int index = geometryTarget->findData(selected); index >= 0)
            geometryTarget->setCurrentIndex(index);
        geometryAccessor = new QComboBox;
        geometryAccessor->setObjectName("geometryAccessor");
        geometryForm->addRow(Studio::tr("Value name"), geometryName);
        geometryForm->addRow(Studio::tr("Geometry object"), geometryTarget);
        geometryForm->addRow(Studio::tr("Quantity"), geometryAccessor);
        auto *geometryHint = new QLabel(Studio::tr("The value follows the geometry automatically. Angles are in radians; lengths and areas use world coordinates."));
        geometryHint->setWordWrap(true);
        geometryForm->addRow(geometryHint);
        const auto updateAccessors = [this, queries] {
            geometryAccessor->clear();
            const QMap<QString, QString> labels{
                {"length", Studio::tr("Length")}, {"radius", Studio::tr("Radius")},
                {"area", Studio::tr("Area")}, {"anglevalue", Studio::tr("Angle (radians)")},
                {"xcoord", Studio::tr("x coordinate")}, {"ycoord", Studio::tr("y coordinate")}, {"uparam",Studio::tr("First curve parameter")},{"vparam",Studio::tr("Second curve parameter")}
            };
            for (const auto &accessor : queries.value(geometryTarget->currentData().toString()))
                geometryAccessor->addItem(labels.value(accessor, accessor), accessor);
        };
        connect(geometryTarget, &QComboBox::currentIndexChanged, this, updateAccessors);
        updateAccessors();
        tabs->addTab(geometryPage, Studio::tr("Geometry value"));

        auto *pointPage = new QWidget;
        auto *pointForm = new QFormLayout(pointPage);
        expressionPointName = field("expressionPointName", nextName("P", used));
        expressionPointX = field("expressionPointX", "0");
        expressionPointY = field("expressionPointY", "0");
        pointForm->addRow(Studio::tr("Point name"), expressionPointName);
        pointForm->addRow(Studio::tr("x expression"), ExpressionInput::withValues(expressionPointX, values, functions));
        pointForm->addRow(Studio::tr("y expression"), ExpressionInput::withValues(expressionPointY, values, functions));
        auto *pointHint = new QLabel(Studio::tr("An expression point follows its inputs. Edit the expressions or change the input objects to move it."));
        pointHint->setWordWrap(true);
        pointForm->addRow(pointHint);
        tabs->addTab(pointPage, Studio::tr("Expression point"));

        auto *functionPage = new QWidget;
        auto *functionForm = new QFormLayout(functionPage);
        functionName = field("functionName", nextName("F", used));
        functionExpression = field("functionExpression", "x^2");
        functionForm->addRow(Studio::tr("Function name"), functionName);
        functionForm->addRow(Studio::tr("Parameter"), new QLabel("x"));
        functionForm->addRow(Studio::tr("Expression"), ExpressionInput::withValues(functionExpression, values));
        auto *functionHint = new QLabel(Studio::tr("A named function is a reusable definition, not a curve. Its body may use built-in functions and named values. Call it in a scalar, point or curve expression, for example F(x)."));
        functionHint->setWordWrap(true);
        functionForm->addRow(functionHint);
        auto *functionPreviewTarget = new MathPreview;
        functionPreviewTarget->setObjectName("functionMathPreview");
        functionForm->addRow(functionPreviewTarget);
        functionPreviewTarget->observe({functionName, functionExpression}, [this] {
            return QJsonObject{{"op", "curvePreview"}, {"kind", "function"},
                               {"name", functionName->text().trimmed()},
                               {"expressions", QJsonArray{functionExpression->text().trimmed()}}};
        }, previewRequest);
        tabs->addTab(functionPage, Studio::tr("Named function"));
        auto *regionPage=new QWidget;
        auto *regionForm=new QFormLayout(regionPage);
        regionName=field("regionName",nextName("R",used));
        regionForm->addRow(Studio::tr("Region name"),regionName);
        regionInput=new RegionInput(boundaries,systems.keys(),values,functions,true,selected);
        regionForm->addRow(regionInput);
        auto *regionGroup=new QGroupBox(Studio::tr("New coordinate system"));
        auto *regionLayout=new QVBoxLayout(regionGroup);
        regionLayout->addWidget(regionCoordinates.widget);
        regionForm->addRow(regionGroup);
        auto updateRegion=[this,regionGroup]{
            regionGroup->setVisible(regionInput->isInequality()&&regionInput->coordinate->currentData().toString().isEmpty());
        };
        connect(regionInput->operation,&QComboBox::currentIndexChanged,this,updateRegion);
        connect(regionInput->coordinate,&QComboBox::currentIndexChanged,this,updateRegion);
        updateRegion();
        auto *regionScroll=new QScrollArea;
        regionScroll->setWidgetResizable(true);regionScroll->setFrameShape(QFrame::NoFrame);regionScroll->setWidget(regionPage);
        tabs->addTab(regionScroll,Studio::tr("Regions"));
        auto *operationPage=new QWidget;
        auto *operationForm=new QFormLayout(operationPage);
        operationName=field("operationName",nextName("G",used));
        operationForm->addRow(Studio::tr("Object name"),operationName);
        operationInput=new CurveOperationInput(paramCurves,levelCurves,points,sliders,values,functions,selected);
        operationForm->addRow(operationInput);
        auto *operationScroll=new QScrollArea;operationScroll->setWidgetResizable(true);operationScroll->setFrameShape(QFrame::NoFrame);operationScroll->setWidget(operationPage);
        tabs->addTab(operationScroll,Studio::tr("Curve operations"));
        systemChanged();
        layout->addWidget(tabs);
        error = new QLabel;
        error->setObjectName("mathError");
        error->setWordWrap(true);
        Theme::setTone(error, "error");
        error->hide();
        layout->addWidget(error);
        auto *buttons = new QDialogButtonBox(QDialogButtonBox::Cancel | QDialogButtonBox::Ok);
        auto *insert = buttons->button(QDialogButtonBox::Ok);
        insert->setObjectName("mathInsert");
        insert->setProperty("uiRole", "primary");
        insert->setText(Studio::tr("Insert"));
        connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
        connect(buttons, &QDialogButtonBox::accepted, this, [this] {
            const auto message = build();
            error->setText(message);
            error->setVisible(!message.isEmpty());
            if (message.isEmpty())
                accept();
        });
        layout->addWidget(buttons);
        // Start with the plot page when a coordinate system is selected.
        if (systems.contains(selected))
            tabs->setCurrentIndex(2);
        else if (boundaries.contains(selected))
            tabs->setCurrentIndex(8);
        else if (queries.contains(selected))
            tabs->setCurrentIndex(5);
        resize(520, 580);
    }

    QString declarations;
    QString primary;
    QStringList hiddenOperands;

private:
    QString build() {
        hiddenOperands.clear();
        QSet<QString> used = existing;
        QStringList lines;
        if (tabs->currentIndex() == 0) {
            primary = scalarName->text().trimmed();
            const auto expression = scalarExpression->text().trimmed();
            if (auto e = checkName(primary, used); !e.isEmpty())
                return e;
            if (auto e = checkExpression(expression); !e.isEmpty())
                return e;
            lines << QString("%1 = scalar(%2)").arg(primary, expression);
        } else if (tabs->currentIndex() == 1) {
            if (auto e = coordinates.build(lines, primary, used); !e.isEmpty())
                return e;
        } else if (tabs->currentIndex() == 3) {
            primary = sliderName->text().trimmed();
            if (auto e = checkName(primary, used); !e.isEmpty()) return e;
            double initial, lo, hi, step;
            if (!readNumber(sliderInitial, initial) || !readNumber(sliderMin, lo) ||
                !readNumber(sliderMax, hi) || !readNumber(sliderStep, step))
                return Studio::tr("Enter finite numbers in decimal or scientific notation.");
            if (!(lo < hi && initial >= lo && initial <= hi && step > 0.))
                return Studio::tr("Slider range must increase, step must be positive, and initial value must lie within the range.");
            lines << QString("%1 = slider(%2, %3, %4, %5)").arg(primary, literal(sliderInitial),
                       literal(sliderMin), literal(sliderMax), literal(sliderStep));
        } else if (tabs->currentIndex() == 4) {
            primary = labelName->text().trimmed();
            if (auto e = checkName(primary, used); !e.isEmpty()) return e;
            const auto anchor = labelAnchor->currentData().toString();
            const auto curve = labelCurve->currentData().toString();
            if (anchor.isEmpty() || curve.isEmpty())
                return Studio::tr("Create a point and curve before adding an expression label.");
            lines << QString("%1 = curvelabel(%2, %3)").arg(primary, anchor, curve);
        } else if (tabs->currentIndex() == 5) {
            primary = geometryName->text().trimmed();
            if (auto e = checkName(primary, used); !e.isEmpty()) return e;
            const auto target = geometryTarget->currentData().toString();
            const auto accessor = geometryAccessor->currentData().toString();
            if (target.isEmpty() || accessor.isEmpty())
                return Studio::tr("Create a supported geometry object before adding a value.");
            lines << QString("%1 = %2(%3)").arg(primary, accessor, target);
        } else if (tabs->currentIndex() == 6) {
            primary = expressionPointName->text().trimmed();
            if (auto e = checkName(primary, used); !e.isEmpty()) return e;
            const auto x = expressionPointX->text().trimmed();
            const auto y = expressionPointY->text().trimmed();
            if (auto e = checkExpression(x); !e.isEmpty()) return e;
            if (auto e = checkExpression(y); !e.isEmpty()) return e;
            lines << QString("%1 = point(%2, %3)").arg(primary, x, y);
        } else if (tabs->currentIndex() == 7) {
            primary = functionName->text().trimmed();
            if (auto e = checkName(primary, used); !e.isEmpty()) return e;
            const auto expression = functionExpression->text().trimmed();
            if (auto e = checkExpression(expression); !e.isEmpty()) return e;
            lines << QString("%1 = function(x, %2)").arg(primary, expression);
        } else if(tabs->currentIndex()==9){
            primary=operationName->text().trimmed();
            if(auto e=checkName(primary,used);!e.isEmpty())return e;
            QString message;const auto definition=operationInput->definition(message);
            if(!message.isEmpty())return message;
            lines<<primary+" = "+definition;
        } else if(tabs->currentIndex()==8) {
            primary=regionName->text().trimmed();
            if(auto e=checkName(primary,used);!e.isEmpty())return e;
            auto coord=regionInput->coordinate->currentData().toString();
            if(regionInput->isInequality()&&coord.isEmpty())
                if(auto e=regionCoordinates.build(lines,coord,used);!e.isEmpty())return e;
            QString regionError;
            const auto definition=regionInput->definition(coord,regionError);
            if(!regionError.isEmpty())return regionError;
            lines<<primary+" = "+definition;
            hiddenOperands=regionInput->hiddenOperands();
        } else {
            primary = plotName->text().trimmed();
            if (auto e = checkName(primary, used); !e.isEmpty())
                return e;
            auto coordinate = plotCoordinate->currentData().toString();
            if (coordinate.isEmpty())
                if (auto e = plotCoordinates.build(lines, coordinate, used); !e.isEmpty())
                    return e;
            const auto selectedKind = curveType->currentData().toString();
            if (PlaneCurveFields::isPlane(selectedKind)) {
                QStringList expressions;
                const auto count=PlaneCurveFields::fields(selectedKind).size();
                for (int i=0;i<count;++i) {
                    auto expression=planeExpressions[i]->text().trimmed();
                    if (auto e=checkExpression(expression);!e.isEmpty()) return e;
                    expressions.append(expression);
                }
                lines << QString("%1 = %2(%3, %4)").arg(primary,selectedKind,coordinate,expressions.join(", "));
                declarations=lines.join('\n');
                return {};
            }
            const auto expression = plotExpression->text().trimmed();
            if (auto e = checkExpression(expression); !e.isEmpty())
                return e;
            double minimum, maximum;
            if (!readNumber(domainMin, minimum) || !readNumber(domainMax, maximum))
                return Studio::tr("Enter finite numbers in decimal or scientific notation.");
            if (!(minimum < maximum))
                return Studio::tr("The function domain must increase.");
            const auto kind = curveType->currentData().toString();
            QString expr = expression;
            if (kind == "parametric") {
                const auto second = secondExpression->text().trimmed();
                if (auto e = checkExpression(second); !e.isEmpty()) return e;
                expr += ", " + second;
            }
            lines << QString("%1 = %2(%3, %4, %5, %6)")
                .arg(primary, kind, coordinate, expr, literal(domainMin), literal(domainMax));
        }
        declarations = lines.join('\n');
        return {};
    }

    const QSet<QString> existing;
    CoordinateFields coordinates, plotCoordinates, regionCoordinates;
    CurveOperationInput *operationInput;QLineEdit *operationName;
    RegionInput *regionInput;
    QLineEdit *regionName;
    QTabWidget *tabs;
    QLineEdit *scalarName, *scalarExpression, *plotName, *plotExpression;
    QComboBox *plotCoordinate, *curveType, *labelAnchor, *labelCurve, *geometryTarget, *geometryAccessor;
    QLabel *plotExpressionLabel, *secondExpressionLabel;
    QLineEdit *secondExpression, *sliderName, *sliderInitial, *sliderMin, *sliderMax, *sliderStep, *labelName;
    QLineEdit *domainMin, *domainMax, *geometryName, *expressionPointName, *expressionPointX, *expressionPointY;
    QLineEdit *functionName, *functionExpression;
    QList<QLineEdit *> planeExpressions;
    QLabel *error;
};
}

void Studio::showMathDialog() {
    if (!idle() || pending())
        return;
    const auto names = document["objects"].toObject().keys();
    auto *dialog = new MathDialog(this, QSet<QString>(names.cbegin(), names.cend()), panel->pointNames(), panel->freePointNames(),
                                  panel->coordinateSystems(), panel->curveNames(), panel->regionBoundaryNames(), panel->parameterCurveNames(),panel->levelCurveNames(),panel->sliderNames(),panel->nameOf(panel->selectedId()),
                                  panel->geometryQueries(), panel->valueNames(), panel->functionNames(),
                                  [this](const QJsonObject &command, QLabel *target) { previewCurve(command, target); });
    connect(dialog, &QDialog::accepted, this, [this, dialog] {
        const auto text = dialog->declarations;
        const auto name = dialog->primary;
        // A coordinate system and its first plot are one normal source edit.
        // The Rust engine alone parses and evaluates expressions.
        QJsonObject command{{"op","append"},{"source",text}};
        if(!dialog->hiddenOperands.isEmpty()){
            QJsonArray edits{command};
            const auto objects=document["objects"].toObject();
            for(const auto &operand:dialog->hiddenOperands)
                if(!objects[operand].toObject()["locked"].toBool())edits.append(QJsonObject{{"op","visibility"},{"name",operand},{"visible",false}});
            command={{"op","batch"},{"edits",edits}};
        }
        session.submit(command, [this, text, name](bool ok) {
            if (ok) {
                panel->select(document["objects"].toObject().value(name).toObject().value("id").toInteger());
            } else {
                const auto error = notice->text();
                source->appendPlainText(text);
                source->setFocus();
                showNotice(error, true);
            }
        });
    });
    panel->openInput(dialog);
}


void Studio::previewCurve(const QJsonObject &command, QLabel *target) {
    auto *preview = dynamic_cast<MathPreview *>(target);
    if (!preview) return;
    const QPointer<MathPreview> guard(preview);
    const auto token = preview->token();
    if (!preview->current(token)) return;
    if (pending()) {
        preview->fail(tr("Apply your source changes to update the canvas."));
        return;
    }
    // Serialize with the ordinary session queue. A newer edit invalidates a
    // queued or in-flight preview immediately; a stale queued request never
    // reaches the engine, and a stale reply never changes the current widget.
    session.enqueue([command, guard, token](Step step) {
        if (!guard || !guard->current(token)) {
            step.finish(true);
            return;
        }
        step.request(command, [step, guard, token](const QJsonObject &reply) {
            const bool ok = reply["ok"].toBool();
            if (guard && guard->current(token)) {
                if (!ok)
                    guard->fail(reply["error"].toString());
                else if (!guard->showPreview(reply))
                    guard->fail(tr("Could not display expression preview."));
            }
            step.finish(ok);
        });
    }, [guard, token](bool ok) {
        if (!ok && guard && guard->awaiting(token))
            guard->fail(tr("Expression preview unavailable."));
    });
}
