#include "studio.h"
#include "canvas/canvas.h"
#include "icons/icons.h"

#include <QAction>
#include <QInputDialog>
#include <QMenu>
#include <QSettings>
#include <QToolButton>

QWidget *Studio::createSnapControl() {
    auto *button=new QToolButton;
    button->setObjectName("snapControl");
    button->setToolButtonStyle(Qt::ToolButtonTextOnly);
    button->setPopupMode(QToolButton::InstantPopup);
    auto *menu=new QMenu(button);
    menu->setObjectName("snapMenu");
    auto *menuAction=menu->menuAction();
    menuAction->setText(tr("Grid and snap"));
    menuAction->setProperty("translationSource",QString::fromUtf8(QT_TR_NOOP("Grid and snap")));
    menuAction->setCheckable(true);
    button->setMenu(menu);
    button->setCheckable(true);
    button->setText(menuAction->text());
    button->setIcon(Icons::get(Icons::Grid));
    button->setIconSize({17, 17});
    button->setToolTip(menuAction->text());
    button->setAccessibleName(menuAction->text());
    connect(menuAction,&QAction::changed,button,[button,menuAction] {
        button->setText(menuAction->text());
        button->setToolTip(menuAction->text());
        button->setAccessibleName(menuAction->text());
        button->setChecked(menuAction->isChecked());
    });

    QSettings settings;
    Canvas::SnapSettings config;
    config.gridVisible=settings.value("workspace/gridVisible",false).toBool();
    config.enabled=settings.value("workspace/snapEnabled",false).toBool();
    config.toGrid=settings.value("workspace/snapGrid",true).toBool();
    config.toGeometry=settings.value("workspace/snapGeometry",true).toBool();
    config.guides=settings.value("workspace/snapGuides",true).toBool();
    config.spacing=settings.value("workspace/gridSpacing",0.).toDouble();
    canvas->setSnapSettings(config);
    menuAction->setChecked(config.enabled);

    auto add=[&](const QString &id,const char *label,const char *detail) {
        auto *action=new QAction(tr(label),this);
        action->setObjectName(id);
        action->setProperty("translationSource",QString::fromUtf8(label));
        action->setProperty("translationDetail",QString::fromUtf8(detail));
        action->setStatusTip(tr(detail));
        action->setToolTip(tr(detail));
        connect(action,&QAction::changed,action,[action] {
            if(action->toolTip()!=action->statusTip())action->setToolTip(action->statusTip());
        });
        menu->addAction(action);
        return action;
    };
    auto toggle=[&](const QString &id,const char *label,const char *detail,bool Canvas::SnapSettings::*field,
                    const char *setting,const QKeySequence &shortcut={}) {
        auto *action=add(id,label,detail);
        action->setCheckable(true);
        action->setChecked(config.*field);
        if(!shortcut.isEmpty()) {
            action->setShortcut(shortcut);
            action->setShortcutContext(Qt::WidgetWithChildrenShortcut);
            canvas->addAction(action);
        }
        connect(action,&QAction::toggled,this,[this,field,setting,menuAction](bool value) {
            auto next=canvas->snapSettings();
            next.*field=value;
            canvas->setSnapSettings(next);
            menuAction->setChecked(next.enabled);
            QSettings().setValue(setting,value);
        });
        return action;
    };
    toggle("gridVisible",QT_TR_NOOP("Show grid"),QT_TR_NOOP("Display the world-coordinate grid (not exported)."),
           &Canvas::SnapSettings::gridVisible,"workspace/gridVisible",Qt::Key_G);
    toggle("snapEnabled",QT_TR_NOOP("Enable snapping"),QT_TR_NOOP("Snap during point creation and dragging; hold Alt to bypass."),
           &Canvas::SnapSettings::enabled,"workspace/snapEnabled",Qt::Key_S);
    menu->addSeparator();
    toggle("snapGeometry",QT_TR_NOOP("Snap to geometry"),QT_TR_NOOP("Snap to points, midpoints, circle centers, intersections and curves."),
           &Canvas::SnapSettings::toGeometry,"workspace/snapGeometry");
    toggle("snapGuides",QT_TR_NOOP("Smart alignment guides"),QT_TR_NOOP("Temporarily align to visible geometry coordinates."),
           &Canvas::SnapSettings::guides,"workspace/snapGuides");
    toggle("snapGrid",QT_TR_NOOP("Snap to grid"),QT_TR_NOOP("Snap to grid intersections."),
           &Canvas::SnapSettings::toGrid,"workspace/snapGrid");
    auto *spacing=add("gridSpacing",QT_TR_NOOP("Grid spacing…"),QT_TR_NOOP("Choose exact world spacing or an adaptive grid."));
    connect(spacing,&QAction::triggered,this,[this] {
        QInputDialog dialog(this);
        dialog.setObjectName("gridSpacingDialog");
        dialog.setInputMode(QInputDialog::DoubleInput);
        dialog.setWindowTitle(tr("Grid spacing"));
        dialog.setLabelText(tr("World units between grid lines (0 = adaptive)"));
        dialog.setDoubleRange(0.,1000000.);
        dialog.setDoubleDecimals(6);
        dialog.setDoubleValue(canvas->snapSettings().spacing);
        if(dialog.exec()!=QDialog::Accepted)return;
        auto options=canvas->snapSettings();
        options.spacing=dialog.doubleValue();
        canvas->setSnapSettings(options);
        QSettings().setValue("workspace/gridSpacing",options.spacing);
    });
    button->setObjectName("snapControl");
    return button;
}
