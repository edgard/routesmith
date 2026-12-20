use super::*;
use crate::controller::Intent;
use gpui_kit::{
    PathPromptOptions,
    component::menu::{DropdownMenu, PopupMenuItem},
};
use routesmith_domain::library::{Edit, Kind};

enum FileAction {
    Backup,
    Replace,
    Export(Vec<String>),
}

impl Library {
    pub(super) fn backup_buttons(&self, busy: bool, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(
                Button::new("backup")
                    .label("Back up organization…")
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, w, cx| v.pick_file(FileAction::Backup, w, cx))),
            )
            .child(
                Button::new("replace")
                    .label("Replace organization…")
                    .disabled(busy)
                    .on_click(cx.listener(|v, _, w, cx| v.pick_file(FileAction::Replace, w, cx))),
            )
    }

    fn pick_file(&self, action: FileAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = self.controller.read(cx).snapshot().cloned() else {
            return;
        };
        cx.spawn_in(window, async move |owner, cx| {
            let path = match action {
                FileAction::Backup => cx
                    .update(|_, cx| {
                        cx.prompt_for_new_path(
                            std::path::Path::new(&std::env::var_os("HOME").unwrap_or_default()),
                            Some("Routesmith.json"),
                        )
                    })
                    .ok()?
                    .await
                    .map(|p| p.map(|p| p.into_iter().collect::<Vec<_>>())),
                _ => {
                    let export = matches!(action, FileAction::Export(_));
                    cx.update(|_, cx| {
                        cx.prompt_for_paths(PathPromptOptions {
                            files: !export,
                            directories: export,
                            multiple: false,
                            prompt: Some(
                                if export {
                                    "Choose GPX folder"
                                } else {
                                    "Choose organization backup"
                                }
                                .into(),
                            ),
                        })
                    })
                    .ok()?
                    .await
                    .map(|p| p.map(|v| v.unwrap_or_default()))
                }
            };
            let _ = owner.update_in(cx, |v, window, cx| {
                let state = v.controller.read(cx);
                if state.busy || state.snapshot().is_none_or(|s| !Arc::ptr_eq(s, &snapshot)) {
                    return;
                }
                let Ok(Ok(mut paths)) = path else {
                    v.controller.update(cx, |c, cx| {
                        c.error = Some("The file picker could not open.".into());
                        cx.notify();
                    });
                    return;
                };
                if paths.len() != 1 {
                    return;
                }
                let path = paths.remove(0);
                let intent = match action {
                    FileAction::Backup => {
                        v.controller
                            .update(cx, |c, cx| c.write(cx, move |d, s| d.backup(s, &path)));
                        return;
                    }
                    FileAction::Replace => Intent::Replace(path),
                    FileAction::Export(ids) => Intent::Export(ids, path),
                };
                v.preview_intent(intent, &v.trigger.clone(), window, cx);
            });
            Some(())
        })
        .detach();
    }

    pub(super) fn new_collection(
        &self,
        title: &'static str,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt(
            Prompt {
                title,
                action: "Create",
                danger: false,
            },
            "Collection names must be unique.",
            [("Name", String::new(), false)],
            window,
            cx,
            move |v, [name], cx| {
                v.save_collection(
                    Edit::Create {
                        name,
                        kind: kind.clone(),
                        query: None,
                    },
                    cx,
                )
            },
        );
    }

    fn save_collection(&self, edit: Edit, cx: &mut Context<Self>) -> Result<(), String> {
        let s = self
            .controller
            .read(cx)
            .snapshot()
            .ok_or("The account changed.")?;
        filters::validate_collection(&s.organization, edit.clone())?;
        self.controller.update(cx, |c, cx| c.organize(edit, cx));
        Ok(())
    }

    pub(super) fn organize(&self, bulk: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        let state = self.controller.read(cx);
        let label = if bulk {
            "Selection actions"
        } else {
            "Organize"
        };
        Button::new("organize").ghost().icon(IconName::FolderPlus).accessibility_label(label).tooltip(label)
            .when(bulk,|b|b.label("Actions"))
            .disabled(state.busy||state.index.is_none())
            .dropdown_menu(move |mut menu,_,cx|{
                let Some(view)=owner.upgrade() else{return menu};
                let v=view.read(cx);
                let Some(s)=v.controller.read(cx).snapshot() else{return menu};
                for (title,kind) in [("New folder",Kind::Folder),("New tag",Kind::Tag)]{
                    let owner=owner.clone();
                    menu=menu.item(PopupMenuItem::new(title).on_click(move |_,w,cx|{
                        let kind=kind.clone();
                        let _=owner.update(cx,|v,cx|v.new_collection(title,kind,w,cx));
                    }));
                }
                if let Some(col)=s.organization.collections.iter().find(|c|c.id==v.query.base){
                    for label in ["Rename collection","Replace smart filters","Remove collection"]{
                        if label=="Replace smart filters"&&col.kind!=Kind::Smart{continue}
                        let col=col.clone();
                        let owner=owner.clone();
                        menu=menu.item(PopupMenuItem::new(label).on_click(move |_,w,cx|{
                            let col=col.clone();
                            let _=owner.update(cx,|v,cx|{
                                let id=col.id.clone();
                                let mut query=col.query.clone();
                                if label=="Remove collection"{
                                    v.prompt(Prompt{title:label,action:"Remove",danger:true},format!("Remove {} and its assignments. Routes stay in your library.",col.name),[],w,cx,move |v,[],cx|{
                                        v.save_collection(Edit::Delete{id:id.clone()},cx)
                                    });
                                }else{
                                    if let Some(q)=&mut query && label=="Replace smart filters"{*q=Query{base:q.base.clone(),..v.query.clone()};}
                                    v.prompt(Prompt{title:label,action:"Save",danger:false},"Replacing filters uses the visible search and filters with the original base.",[("Name",col.name.clone(),false)],w,cx,move |v,[name],cx|{
                                        v.save_collection(Edit::Change{id:id.clone(),name,query:query.clone()},cx)
                                    });
                                }
                            });
                        }));
                    }
                }
                let ids:Vec<_>=v.ids().filter(|id|v.selection.ids().contains(*id)).map(str::to_owned).collect();
                if ids.is_empty(){return menu}
                menu=menu.separator();
                let archive= !v.results.as_ref().unwrap().index.shelf(&v.query.base).archived;
                let title=if archive{"Archive"}else{"Return from Archive"};
                let ids=Rc::new(ids);
                let add_action=|label:String,make:Box<dyn Fn(Vec<String>)->Edit>|{
                    let owner=owner.clone();
                    let snapshot=s.clone();
                    let ids=ids.clone();
                    PopupMenuItem::new(label).on_click(move |_,w,cx|{
                        let _=owner.update(cx,|v,cx|{
                            if v.controller.read(cx).snapshot().is_none_or(|s|!Arc::ptr_eq(s,&snapshot)){return}
                            let edit=make(ids.as_ref().clone());
                            if let Edit::Archive{value,ref ids}=edit{
                                v.prompt(Prompt{title,action:title,danger:false},format!("{} routes · {}",ids.len(),if value{"Exclude from analysis and Full Auto without deleting them from Komoot."}else{"Include in analysis and Full Auto again."}),[],w,cx,move |v,[],cx|{
                                    v.controller.update(cx,|c,cx|c.organize(edit.clone(),cx));Ok(())
                                });
                            }else{
                                v.controller.update(cx,|c,cx|c.organize(edit,cx));
                            }
                        });
                    })
                };
                menu=menu.item(add_action(format!("{title} {} routes",ids.len()),Box::new(move |ids|Edit::Archive{ids,value:archive})))
                    .item(add_action("Move to Unfiled".into(),Box::new(|ids|Edit::Move{ids,folder:None})));
                for col in &s.organization.collections{
                    let id=col.id.clone();
                    match col.kind{
                        Kind::Smart=>continue,
                        Kind::Folder=>menu=menu.item(add_action(format!("Move to {}",col.name),Box::new(move |ids|Edit::Move{ids,folder:Some(id.clone())}))),
                        Kind::Tag=>for add in [true,false]{
                            let tag=id.clone();
                            menu=menu.item(add_action(format!("{} tag {}",if add{"Add"}else{"Remove"},col.name),Box::new(move |ids|Edit::Tag{ids,tag:tag.clone(),add})));
                        }
                    }
                }
                let owner=owner.clone();
                let snapshot=s.clone();
                menu.item(PopupMenuItem::new(format!("Export {} GPX…",ids.len())).on_click(move |_,w,cx|{
                    let _=owner.update(cx,|v,cx|{
                        if v.controller.read(cx).snapshot().is_some_and(|s|Arc::ptr_eq(s,&snapshot)){v.pick_file(FileAction::Export(ids.as_ref().clone()),w,cx)}
                    });
                }))
            })
    }
}
