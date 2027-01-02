#pragma once

#include "editor/source_editor.h"
#include <QHash>
#include <QIcon>
#include <QJsonObject>
#include <QMap>
#include <QPointer>
#include <QSet>
#include <QStringList>
#include <QWidget>
#include <utility>
#include <functional>

class QAction;
class QComboBox;
class QToolButton;
class QCheckBox;
class QDialog;
class QLabel;
class QLineEdit;
class QPushButton;
class QTabWidget;
class QSlider;
class QScrollArea;
class QResizeEvent;
class QVBoxLayout;
class QTreeWidget;
class QTreeWidgetItem;

class Inspector final : public QWidget {
    Q_OBJECT

public:
    explicit Inspector(QWidget *parent = nullptr);
    void updateScene(const QJsonObject &reply, bool newDocument);
    void setDiagnostics(const QJsonArray &details, const QJsonArray &undefined);
    void setSourceError(const QString &message, int line);
    void locateDiagnosticLine(int line);
    void select(qint64 id);
    void selectMany(const QList<qint64> &ids, qint64 primary = 0);
    QList<qint64> selectedIds() const;
    QStringList selectedNames() const;
    qint64 selectedId() const;
    QSet<qint64> motionAffected(const QList<qint64> &ids) const;
    QString arrangementIssue(int minimum) const;
    QString translationIssue(const QList<qint64> &ids) const;
    void setSelectedVisibility(bool visible);
    void setSelectedLock(bool locked);
    void setSelectedPointName(bool visible);
    void retranslate();
    bool selectedIsPoint() const;
    bool selectedCanMeasure() const;
    bool selectedHasRenderable() const;
    QStringList pointNames() const;
    QStringList freePointNames() const;
    QStringList valueNames() const;
    QStringList functionNames() const;
    QMap<QString, QStringList> geometryQueries() const;
    QStringList curveNames() const;
    QStringList regionBoundaryNames() const;
    QStringList parameterCurveNames() const;
    QStringList levelCurveNames() const;
    QStringList sliderNames() const;
    bool isSliderDragging() const { return sliderGesture != 0; }
    void cancelSliderDrag();
    QMap<QString, QJsonObject> coordinateSystems() const;
    QString nameOf(qint64 id) const;
    QString kindOf(qint64 id) const;
    QList<qint64> inputsOf(qint64 id) const;
    bool isPointId(qint64 id) const;
    bool isHelper(qint64 id) const;
    void setSelectionActions(const QList<QAction*> &actions);
    QString objectTip(qint64 id) const;
    void locateSource();
    void rename();
    void changeColor(QColor color);
    void editStyle();
    void setDraft(bool draft);
    void updatePropertyBudget();
    bool hasDraft() const { return draft; }
    void setBusy(bool busy);
    void openInput(QDialog *dialog);
    void pauseInput(bool paused);

    SourceEditor *const source;
    QTreeWidget *objects;
    QPushButton *const apply;
    QPushButton *const restore;
    QPushButton *editName;
    QPushButton *custom;
    QPushButton *editStyleButton;
    QPushButton *addMeasurement;
    QPushButton *locate;
    QPushButton *arrangeButton;
    QCheckBox *visibleCheck;
    QCheckBox *pointLabelCheck;
    QCheckBox *lockedCheck;

signals:
    void selectionChanged(qint64 id, const QList<qint64> &inputs);
    void selectionSetChanged(const QList<qint64> &ids, qint64 primary, const QList<qint64> &inputs);
    void hoverRequested(qint64 id);
    void contextRequested(qint64 id, QPoint globalPosition);
    void editRequested(const QJsonObject &command);
    void sliderMoved(const QJsonObject &command, bool preview);
    void sliderCancelled();
    void expressionEditRequested(const QJsonObject &command, std::function<void(bool)> done);
    void curvePreviewRequested(const QJsonObject &command, QLabel *target);

protected:
    void resizeEvent(QResizeEvent *event) override;

private:
    struct Object {
        QTreeWidgetItem *item;
        QString kind;
        QList<qint64> inputs;
        QJsonValue measure;
        QString display;
        int line;
        QJsonObject appearance;
        QJsonObject numerical;
        bool hidden = false;
        bool labelHidden = false;
        bool locked = false;
        bool manual = false;
        bool autoHelper = false;

        bool isLabel() const {
            return kind == "formula" || kind == "text" || kind == "legend" || kind == "measure" || kind == "curvelabel";
        }
        bool isPoint() const {
            return kind == "point" || kind == "expressionpoint" || kind == "pointon" || kind == "curveintersect" || kind == "levelintersect" || kind == "midpoint" || kind == "center" || kind == "intersect" || kind == "foot";
        }
        bool renderable() const { return kind != "scalar" && kind != "slider" && kind != "geometryvalue" && kind != "function"; }
        QColor color() const { return QColor(appearance.value("color").toString()); }
    };
    void buildProperties();
    void buildNumericalControls(QVBoxLayout *side);
    void updateNumericalControls();
    void updateSliderHint(bool invalid = false);
    void updateNumericalEnabled();
    void retranslateNumerical();
    void editCurve();
    void editPath();
    void editRegion();
    void editCurveOperation();
    void editExpression();
    double sliderValueAt(int position) const;
    bool sliderEvent(QObject *watched, QEvent *event);
    QPointer<QDialog> inputDialog;
    void updateAppearance(Object &object, const QJsonObject &item);
    void rebuild(const QJsonArray &rows, const QList<qint64> &selection, qint64 primary, bool newDocument);
    void restoreSelection(const QList<qint64> &ids, qint64 primary);
    void emitEdits(const QJsonArray &edits, bool batch);
    static QHash<QString, QString> kindLabels();
    static QHash<QString, QString> groupTitles();
    void filterObjects();
    void regroupHelpers();
    void expandGroups(bool expanded);
    bool eventFilter(QObject *watched, QEvent *event) override;
    void hover(qint64 id);
    static std::pair<QString, QString> formattedMeasure(const Object &object);
    void showSelection();
    void showMeasure(const Object &object);
    void updateSelectedDiagnostic();

    const QIcon visibleIcon, hiddenIcon, lockIcon;
    QHash<qint64, Object> byId;
    QHash<int, qint64> byLine;
    QHash<qint64, QStringList> issuesById;
    QSet<qint64> undefinedIds;
    QLabel *objectDiagnostic = nullptr;
    QLabel *sourceError = nullptr;
    QPushButton *sourceErrorLocate = nullptr;
    int sourceErrorLine = 0;
    QHash<qint64, QList<qint64>> directDependents;
    QTabWidget *tabs;
    QScrollArea *propertyScroll = nullptr;
    QWidget *properties;
    QWidget *propertyDetails;
    QLineEdit *objectSearch;
    QComboBox *objectFilter;
    QWidget *selectionActions;
    QList<QToolButton*> quickActions;
    QHash<QString, bool> groupExpanded;
    QHash<QString, bool> filteredExpanded;
    QString activeFilter;
    QString pressedGroup;
    QLabel *colorTitle;
    QLabel *symbol;
    QLabel *name;
    QLabel *type;
    QLabel *inputsLabel;
    QPushButton *series;
    QLabel *measureLabel;
    QLabel *measure;
    QLabel *empty;
    QList<QPushButton *> inputs;
    QList<QPushButton *> colors;
    qint64 lastPrimary = 0;
    qint64 hovered = 0;
    qint64 pressedEye = 0;
    bool draft = false;
    QWidget *numericalControls;
    QWidget *sliderControls;
    QSlider *sliderThumb;
    QLabel *sliderBounds;
    QLineEdit *sliderExact;
    QPushButton *sliderApply;
    QLabel *curveExpression;
    QPushButton *curveEditButton;
    QPushButton *expressionEditButton;
    qint64 sliderGesture = 0;
    int sliderStartPosition = 0;
    double sliderMinimum = 0., sliderMaximum = 1., sliderStep = 1.;
    double sliderCommitted = 0.;
    bool sliderPreviewSent = false;
    bool busy = false;
};
