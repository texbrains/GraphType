#include "studio.h"
#include "inspector.h"
#include "canvas/canvas.h"
#include "icons/icons.h"
#include <QPointer>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QInputDialog>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
#include <QTimer>
#include <cmath>
#include <algorithm>

namespace {
struct Choice { const char *mode; const char *label; Icons::Shape icon; };
const Choice choices[]={
    {"segment",QT_TRANSLATE_NOOP("Studio","Segment"),Icons::Segment},
    {"line",QT_TRANSLATE_NOOP("Studio","Line"),Icons::Line},
    {"midpoint",QT_TRANSLATE_NOOP("Studio","Midpoint"),Icons::Point},
    {"distance",QT_TRANSLATE_NOOP("Studio","Measure distance"),Icons::Measure},
    {"perpendicularbisector",QT_TRANSLATE_NOOP("Studio","Perpendicular bisector"),Icons::Bisector},
    {"circle",QT_TRANSLATE_NOOP("Studio","Circle (choose center)"),Icons::Circle},
    {"arrow",QT_TRANSLATE_NOOP("Studio","Arrow (choose start)"),Icons::Arrow},
    {"triangle",QT_TRANSLATE_NOOP("Studio","Triangle"),Icons::Polygon},
    {"incircle",QT_TRANSLATE_NOOP("Studio","Incircle"),Icons::Circle},
    {"circumcircle",QT_TRANSLATE_NOOP("Studio","Circumcircle"),Icons::Circle},
    {"angle",QT_TRANSLATE_NOOP("Studio","Angle (choose vertex)"),Icons::Angle},
    {"rightangle",QT_TRANSLATE_NOOP("Studio","Right angle (choose vertex)"),Icons::RightAngle},
    {"bisector",QT_TRANSLATE_NOOP("Studio","Angle bisector (choose vertex)"),Icons::Bisector},
    {"foot",QT_TRANSLATE_NOOP("Studio","Foot of perpendicular"),Icons::Foot},
    {"parallel",QT_TRANSLATE_NOOP("Studio","Parallel line"),Icons::Parallel},
    {"perpendicular",QT_TRANSLATE_NOOP("Studio","Perpendicular line"),Icons::Perpendicular},
    {"intersect",QT_TRANSLATE_NOOP("Studio","Intersection (branch 1)"),Icons::Intersect},
    {"intersect2",QT_TRANSLATE_NOOP("Studio","Intersection (branch 2)"),Icons::Intersect},
    {"linebisector",QT_TRANSLATE_NOOP("Studio","Line bisector (branch 1)"),Icons::Bisector},
    {"linebisector2",QT_TRANSLATE_NOOP("Studio","Line bisector (branch 2)"),Icons::Bisector},
    {"tangent",QT_TRANSLATE_NOOP("Studio","Tangent (branch 1)"),Icons::Tangent},
    {"tangent2",QT_TRANSLATE_NOOP("Studio","Tangent (branch 2)"),Icons::Tangent},
    {"measure",QT_TRANSLATE_NOOP("Studio","Measure object"),Icons::Measure},
    {"center",QT_TRANSLATE_NOOP("Studio","Circle center"),Icons::Point},
    {"pointon",QT_TRANSLATE_NOOP("Studio","Point on curve"),Icons::Point},
    {"tangentat",QT_TRANSLATE_NOOP("Studio","Tangent at parameter"),Icons::Tangent},
    {"trim",QT_TRANSLATE_NOOP("Studio","Trim curve"),Icons::Bezier},
    {"union",QT_TRANSLATE_NOOP("Studio","Region union"),Icons::Polygon},
    {"intersection",QT_TRANSLATE_NOOP("Studio","Region intersection"),Icons::Polygon},
    {"difference",QT_TRANSLATE_NOOP("Studio","Region difference"),Icons::Polygon},
    {"xor",QT_TRANSLATE_NOOP("Studio","Region exclusive or"),Icons::Polygon},
    {"keepHelper",QT_TRANSLATE_NOOP("Studio","Keep as regular point"),Icons::Point}
};
}

void Studio::createSelectionCommands(){
    for(const auto &choice:choices){
        const QString mode=choice.mode;
        auto *action=new QAction(Icons::get(choice.icon),{},this);
        action->setObjectName("selected_"+mode);
        action->setProperty("selectionLabel",QString::fromUtf8(choice.label));
        action->setVisible(false);
        addAction(action);
        connect(action,&QAction::triggered,this,[this,mode]{runSelectionCommand(mode);});
        commands.selected.insert(mode,action);
    }
    commands.cleanupHelpers=new QAction(tr("Clean unused automatic helpers"),this);
    commands.cleanupHelpers->setObjectName("cleanupHelpers");
    commands.cleanupHelpers->setProperty("translationSource",QString("Clean unused automatic helpers"));
    addAction(commands.cleanupHelpers);
    connect(commands.cleanupHelpers,&QAction::triggered,this,&Studio::cleanupHelpers);
}

QStringList Studio::selectionModes() const {
    const auto ids=panel->selectedIds();
    if(ids.isEmpty()||ids.size()>3)return {};
    auto point=[&](qint64 id){return panel->isPointId(id);};
    auto edge=[&](qint64 id){auto k=panel->kindOf(id);return k=="segment"||k=="arrow";};
    auto axis=[&](qint64 id){const auto k=panel->kindOf(id);return edge(id)||QStringList{"line","parallel","perpendicular","bisector","linebisector","tangent","tangentat","leveltangent"}.contains(k);};
    auto circle=[&](qint64 id){return QStringList{"circle","incircle","circumcircle"}.contains(panel->kindOf(id));};
    auto region=[&](qint64 id){return circle(id)||QStringList{"region","triangle","closedpath"}.contains(panel->kindOf(id));};
    auto curve=[&](qint64 id){return axis(id)||circle(id)||QStringList{"plot","parametric","polar","path","closedpath","conic","trim"}.contains(panel->kindOf(id));};
    const auto first=ids.first();
    QStringList modes;
    if(ids.size()==1){
        const auto kind=panel->kindOf(first);
        if(panel->isHelper(first))modes<<"keepHelper";
        if(edge(first))modes<<"midpoint"<<"perpendicular"<<"parallel"<<"perpendicularbisector";
        else if(axis(first))modes<<"perpendicular"<<"parallel"<<"foot";
        if(kind=="triangle")modes<<"incircle"<<"circumcircle";
        if(circle(first))modes<<"center";
        if(panel->selectedCanMeasure()&&(point(first)||edge(first)||circle(first)||kind=="triangle"||kind=="angle"||kind=="rightangle"))modes<<"measure";
        if(curve(first))modes<<"pointon"<<"tangentat"<<"trim";
    }else if(ids.size()==2){
        const auto second=ids.last();
        if(point(first)&&point(second))modes<<"segment"<<"midpoint"<<"distance"<<"line"<<"perpendicularbisector"<<"circle"<<"arrow";
        else if((point(first)&&axis(second))||(axis(first)&&point(second)))modes<<"foot"<<"perpendicular"<<"parallel";
        else if((point(first)&&circle(second))||(circle(first)&&point(second)))modes<<"tangent"<<"tangent2";
        else if((axis(first)||circle(first))&&(axis(second)||circle(second))){
            modes<<"intersect";
            if(circle(first)||circle(second))modes<<"intersect2";
            else modes<<"linebisector"<<"linebisector2";
            if(edge(first)&&edge(second)){
                const auto refs=panel->inputsOf(first),other=panel->inputsOf(second);
                int common=0;for(auto id:refs)common+=other.contains(id);
                if(common==1)modes<<"angle"<<"bisector"<<"rightangle";
            }
        }
        if(region(first)&&region(second))modes<<"union"<<"intersection"<<"difference"<<"xor";
    }else if(std::ranges::all_of(ids,point))modes<<"triangle"<<"circumcircle"<<"angle"<<"incircle"<<"bisector"<<"rightangle";
    return modes;
}

void Studio::updateSelectionCommands(bool ready){
    const auto modes=ready?selectionModes():QStringList{};
    for(auto it=commands.selected.begin();it!=commands.selected.end();++it){
        auto *action=it.value();
        const auto label=tr(action->property("selectionLabel").toString().toUtf8().constData());
        action->setProperty("shortText",label);
        action->setText(tr("Selected: %1").arg(label));
        action->setStatusTip(tr("Use the current selection as construction inputs."));
        action->setToolTip(action->text());
        const bool applicable=modes.contains(it.key());
        action->setVisible(applicable);action->setEnabled(applicable);
    }
    QList<QAction*> quick;
    for(const auto &mode:modes.mid(0,3))quick<<commands.selected.value(mode);
    panel->setSelectionActions(quick);
    // No global cleanup of ordinary free points or hidden objects.
    commands.cleanupHelpers->setEnabled(ready);
}

void Studio::runSelectionCommand(const QString &mode){
    if(!idle()||pending()||!selectionModes().contains(mode))return;
    auto ids=panel->selectedIds();const auto revision=session.revision();
    if(commands.select->isEnabled())commands.select->trigger();
    const auto first=ids.first();
    if(mode=="keepHelper") {session.submit({{"op","keepHelper"},{"name",panel->nameOf(first)}});return;}
    if(mode=="center"&&panel->kindOf(first)=="circle"){
        const auto refs=panel->inputsOf(first);
        if(!refs.isEmpty()){panel->select(refs.first());canvas->setHover(refs.first());}
        return;
    }
    if(ids.size()==1&&QStringList{"perpendicular","parallel","foot"}.contains(mode)){
        if(auto *action=findChild<QAction*>(mode,Qt::FindDirectChildrenOnly);action&&action->isEnabled()){
            action->trigger();
            if(!canvas->seedReference(first))showNotice(tr("Select a defined visible reference line first."),true);
        }
        return;
    }
    if(QStringList{"pointon","tangentat","trim"}.contains(mode)){parameterConstruction(mode,first);return;}
    const bool region=QStringList{"union","intersection","difference","xor"}.contains(mode);
    const bool vertex=ids.size()==3&&QStringList{"angle","bisector","rightangle"}.contains(mode);
    auto submit=[this,mode,revision,region](QList<qint64> ordered){
        if(revision!=session.revision()||pending()||!idle()){showNotice(tr("The drawing changed. Please try again."),true);return;}
        if(region||mode=="center"){
            QJsonArray array;for(auto id:ordered)array.append(id);
            submitDrawing({{"op","construct"},{"mode",mode},{"ids",array}});return;
        }
        QString op=mode;int branch=0;
        if(QStringList{"intersect","intersect2","linebisector","linebisector2","tangent","tangent2"}.contains(mode)){
            branch=mode.endsWith('2')?2:1;if(branch==2)op.chop(1);
        }
        QJsonArray points;for(auto id:ordered)points.append(QJsonObject{{"id",id}});
        addDrawing(op,points,{},branch);
    };
    if(vertex||mode=="circle"||mode=="arrow"||mode=="difference"){
        auto *dialog=new QInputDialog(this);
        dialog->setObjectName("selectionRoleInput");
        dialog->setWindowTitle(commands.selected[mode]->property("shortText").toString());
        dialog->setLabelText(vertex?tr("Choose the vertex of the angle."):mode=="circle"?tr("Choose the circle center."):mode=="arrow"?tr("Choose the arrow start."):tr("Choose the region to subtract from."));
        QStringList names;for(auto id:ids)names<<panel->nameOf(id);
        dialog->setComboBoxItems(names);dialog->setTextValue(QString());
        connect(dialog,&QInputDialog::textValueSelected,this,[ids,names,vertex,submit](const QString &name){
            const int idx=names.indexOf(name);if(idx<0)return;
            auto ordered=ids;const auto chosen=ordered.takeAt(idx);ordered.insert(vertex?1:0,chosen);submit(ordered);
        });
        panel->openInput(dialog);return;
    }
    submit(ids);
}

void Studio::parameterConstruction(const QString &mode,qint64 id){
    const auto revision=session.revision();
    session.enqueue([this,mode,id,revision](Step step){
        step.request({{"op","curveDomain"},{"id",id}},[this,mode,id,revision,step](const QJsonObject &reply){
            const bool ok=reply["ok"].toBool();const auto domain=reply["domain"].toArray();
            step.finish(ok);
            if(!ok||domain.size()!=2)return;
            auto *dialog=new QDialog(this);dialog->setObjectName("selectionParameterInput");
            dialog->setWindowTitle(commands.selected[mode]->property("shortText").toString());
            auto *form=new QFormLayout(dialog);
            auto number=[](double v){return QString::number(v,'g',17);};
            const double lo=domain[0].toDouble(),hi=domain[1].toDouble();
            auto *hint=new QLabel(tr("Native parameter range: %1 to %2").arg(number(lo),number(hi)));hint->setWordWrap(true);form->addRow(hint);
            const int count=mode=="trim"?2:1;QList<QLineEdit*> fields;
            for(int i=0;i<count;++i){auto *field=new QLineEdit(number(count==2?(i?hi:lo):lo/2.+hi/2.));field->setObjectName(QString("selectionParameter%1").arg(i));form->addRow(i?tr("End parameter"):count==2?tr("Start parameter"):tr("Parameter"),field);fields<<field;}
            auto *error=new QLabel;error->setWordWrap(true);form->addRow(error);
            auto *buttons=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel);form->addRow(buttons);
            connect(buttons,&QDialogButtonBox::rejected,dialog,&QDialog::reject);
            connect(buttons,&QDialogButtonBox::accepted,dialog,[this,dialog,buttons,error,fields,id,mode,revision,lo,hi]{
                if(revision!=session.revision()||pending()){error->setText(tr("The drawing changed. Please try again."));return;}
                QJsonArray params;for(auto *field:fields){bool ok=false;const auto v=field->text().toDouble(&ok);if(!ok||!std::isfinite(v)||v<lo||v>hi){error->setText(tr("Enter a finite parameter within the displayed range."));return;}params.append(v);}
                if(params.size()==2&&params[0].toDouble()>=params[1].toDouble()){error->setText(tr("The end parameter must exceed the start parameter."));return;}
                buttons->setEnabled(false);QPointer<QDialog> guard(dialog);
                submitDrawing({{"op","construct"},{"mode",mode},{"ids",QJsonArray{id}},{"parameters",params}},[guard,buttons,error](bool ok,const QString &reason){if(!guard)return;if(ok)guard->accept();else{buttons->setEnabled(true);error->setText(reason);}});
            });
            dialog->resize(400,dialog->sizeHint().height());panel->openInput(dialog);
        });
    });
}

void Studio::cleanupHelpers(){
    if(!idle()||pending())return;
    session.enqueue([this](Step step){step.request({{"op","helperPreview"}},[this,step](const QJsonObject &reply){
        if(!reply["ok"].toBool()){step.finish(false);return;}
        const auto helpers=reply["helpers"].toArray();
        if(helpers.isEmpty()){step.finish(true);showNotice(tr("No unused automatic helpers."));return;}
        QStringList names;for(auto value:helpers)names<<value.toString();
        auto *box=new QMessageBox(QMessageBox::Question,tr("Clean unused automatic helpers"),tr("Remove %1 unused automatic points? Ordinary, locked and referenced points will be kept.").arg(names.size()),QMessageBox::Ok|QMessageBox::Cancel,this);
        box->setObjectName("cleanupHelperConfirmation");box->setOption(QMessageBox::Option::DontUseNativeDialog);box->setAttribute(Qt::WA_DeleteOnClose);
        box->setTextFormat(Qt::PlainText);box->setInformativeText(names.mid(0,12).join(", ")+(names.size()>12?QStringLiteral(" …"):QString()));box->setDetailedText(names.join(", "));box->setDefaultButton(QMessageBox::Cancel);
        connect(box,&QDialog::finished,this,[step,helpers](int result){if(result==QMessageBox::Ok)step.edit({{"op","cleanupHelpers"},{"names",helpers}});else step.finish(false);});
        connect(&session,&Session::interrupted,box,&QDialog::reject);box->open();
    });});
}
