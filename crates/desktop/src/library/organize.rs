use super::*;
use crate::controller::Intent;
use gpui_kit::{
    PathPromptOptions,
    component::menu::{DropdownMenu, PopupMenuItem},
};
use routesmith_domain::library::{Edit, Kind};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Menu {
    Collections,
    Selection,
    Tag,
    Move,
}

pub(super) struct CollectionForm {
    pub(super) input: Entity<InputState>,
    title: &'static str,
    kind: Kind,
    assign: Vec<String>,
    error: Option<String>,
    trigger: FocusHandle,
}

enum FileAction {
    Backup,
    Replace,
    Export(Vec<String>, u64),
}

impl Library {
    pub(super) fn backup_buttons(&self, busy: bool, cx: &Context<Self>) -> impl IntoElement {
        Button::new("backup")
            .inline_action()
            .label("Back up or restore")
            .disabled(busy)
            .on_click(cx.listener(|v, _, w, cx| {
                let Some(s) = v.controller.read(cx).snapshot().cloned() else { return };
                let count = s.inventory.routes.len();
                let archived = s
                    .inventory
                    .routes
                    .iter()
                    .filter(|r| s.organization.assignments.get(&r.id).is_some_and(|a| a.archived))
                    .count();
                let heading = format!("LIBRARY   /   DATA   /   ACCOUNT {}", s.account);
                let before = s.clone();
                let controller = v.controller.clone();
                v.notice(
                    heading,
                    "Library backup",
                    move |cx| {
                        let unavailable = controller.read(cx).snapshot().is_none_or(|s| !Arc::ptr_eq(s, &before));
                        div()
                            .child("Save a private file for this account, or preview a backup before replacing local organization.")
                            .child(style::detail_line(
                                format!("{count} routes · {archived} archived"),
                                "Includes folders, smart folders, tags, favorites and archived status.",
                            ))
                            .child(style::detail_line(
                                "Excluded from the file",
                                "Routes, GPX, home area, logins, settings, permissions and History stay out of backups.",
                            ))
                            .child(style::detail_line("Restore a backup", "Check the account and matched routes."))
                            .child(
                                Button::new("replace")
                                    .inline_action()
                                    .label("Preview restore")
                                    .disabled(unavailable)
                                    .on_click(cx.listener(|v, _, w, cx| {
                                        w.close_dialog(cx);
                                        v.pick_file(FileAction::Replace, w, cx)
                                    })),
                            )
                    },
                    move |cx| {
                        sheet_footer()
                            .child(style::dismiss("Close"))
                            .child(Button::new("save-backup").main_action().label("Save backup").on_click(cx.listener({
                                let s = s.clone();
                                move |v, _, w, cx| {
                                    w.close_dialog(cx);
                                    if v.controller.read(cx).snapshot().is_some_and(|a| Arc::ptr_eq(a, &s)) {
                                        v.pick_file(FileAction::Backup, w, cx)
                                    }
                                }
                            })))
                    },
                    w,
                    cx,
                );
            }))
    }

    pub(super) fn pick_export(
        &self,
        ids: Vec<String>,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_file(FileAction::Export(ids, id), window, cx);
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
                    let export = matches!(action, FileAction::Export(..));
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
                if let FileAction::Export(_,id) = &action && !matches!(&path,Ok(Ok(paths)) if paths.len()==1) {
                    v.controller.update(cx,|c,_| c.abandon_folder(*id));
                }
                let Ok(Ok(mut paths)) = path else {
                    v.notice("LIBRARY   /   FILES", "Couldn’t open the file picker",
                        |_| div().child("Try choosing a file or folder again."),
                        |_| sheet_footer().child(style::dismiss("Close")), window, cx);
                    return;
                };
                if paths.len() != 1 {
                    return;
                }
                let state = v.controller.read(cx);
                let changed = matches!(&action, FileAction::Export(ids,id)
                    if state.choosing.as_ref().is_none_or(|p|p.id!=*id) || ids.len() != v.selection.ids().len() || !ids.iter().all(|id| v.selection.ids().contains(id)));
                if changed || state.busy || state.revoking || state.snapshot().is_none_or(|s| !Arc::ptr_eq(s, &snapshot)) {
                    if let FileAction::Export(_,id)=action {v.controller.update(cx,|c,_| c.abandon_folder(id));}
                    v.notice("LIBRARY   /   FILES", "The library or selection changed",
                        |_| div().child("No files or routes were changed. Check the current selection and try again."),
                        |_| sheet_footer().child(style::dismiss("Close")), window, cx);
                    return;
                }
                let path = paths.remove(0);
                let intent = match action {
                    FileAction::Backup => {
                        v.controller.update(cx, |c, cx| c.backup(path, cx));
                        return;
                    }
                    FileAction::Replace => Intent::Replace(path),
                    FileAction::Export(ids, _) => Intent::Export(ids, path),
                };
                v.preview_intent(intent, &v.trigger.clone(), window, cx);
            });
            Some(())
        })
        .detach();
    }

    pub(super) fn new_collection(
        &mut self,
        title: &'static str,
        kind: Kind,
        assign: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.exit_review();
        self.map.open = false;
        self.page = Page::Library;
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(&input, window, |view, input, event, window, cx| {
            let Some(form) = view.collection.as_mut().filter(|form| &form.input == input) else {
                return;
            };
            match event {
                InputEvent::PressEnter {
                    secondary: false,
                    shift: false,
                } if !input.read(cx).is_composing() => view.create_collection(window, cx),
                InputEvent::Change if form.error.take().is_some() => cx.notify(),
                _ => (),
            }
        })
        .detach();
        let trigger = window
            .focused(cx)
            .unwrap_or_else(|| self.navigation.clone());
        window.focus(&input.focus_handle(cx), cx);
        self.collection = Some(CollectionForm {
            input,
            title,
            assign: if assign {
                self.selected_ids()
            } else {
                Vec::new()
            },
            kind,
            error: None,
            trigger,
        });
        cx.notify();
    }

    pub(super) fn close_collection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = self.collection.take() {
            window.focus(&form.trigger, cx);
            cx.notify();
        }
    }

    fn create_collection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.collection else { return };
        let state = self.controller.read(cx);
        if state.busy || state.revoking {
            return;
        }
        let name = form.input.read(cx).value().trim().to_owned();
        let edit = Edit::Create {
            name: name.clone(),
            kind: form.kind.clone(),
            query: (form.kind == Kind::Smart).then(|| self.query.clone()),
        };
        let result = if form.assign.is_empty() {
            self.save_collection(edit, cx)
        } else if form.assign.len() != self.selection.ids().len()
            || !form
                .assign
                .iter()
                .all(|id| self.selection.ids().contains(id))
        {
            Err("Selection changed. Cancel and choose the routes again.".into())
        } else {
            filters::validate_collection(&state.snapshot().unwrap().organization, edit).map(|_| {
                let edit = Edit::CreateAndAssign {
                    name,
                    kind: form.kind.clone(),
                    ids: form.assign.clone(),
                };
                self.controller.update(cx, |c, cx| c.organize(edit, cx));
            })
        };
        match result {
            Ok(()) => self.close_collection(window, cx),
            Err(message) => {
                window.focus(&form.input.focus_handle(cx), cx);
                self.collection.as_mut().unwrap().error = Some(message);
                cx.notify();
            }
        }
    }

    pub(super) fn collection_bar(
        &self,
        form: &CollectionForm,
        width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let smart = form.kind == Kind::Smart;
        let state = self.controller.read(cx);
        let stacked = width / text_scale(cx) < 910.;
        let hint = div()
            .text_size(text_units(14.))
            .line_height(text_units(20.))
            .map(|el| {
                if let Some(message) = &form.error {
                    el.id(if smart {
                        "folder-error"
                    } else {
                        "validation-error"
                    })
                    .test_support()
                    .role(gpui_kit::Role::Alert)
                    .aria_label(message.clone())
                    .text_color(rgb(RISK))
                    .child(message.clone())
                    .into_any_element()
                } else {
                    el.text_color(rgb(SLATE))
                        .child(match form.assign.len() {
                            0 if smart => "Saves the current search and filters.".into(),
                            0 => "Only in Routesmith.".into(),
                            1 => "1 selected route · Only in Routesmith.".into(),
                            n => format!("{n} selected routes · Only in Routesmith."),
                        })
                        .into_any_element()
                }
            });
        let (inline, below) = if stacked {
            (None, Some(hint))
        } else {
            (Some(hint), None)
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .pb(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .min_h(px(56.))
                    .child(form.title)
                    .child(
                        div()
                            .flex_1()
                            .when(!stacked, |el| el.max_w(px(280.)))
                            .min_w(px(120.))
                            .child(
                                Input::new(&form.input)
                                    .id(if smart { "folder-name" } else { "Name" })
                                    .aria_label(if smart { "Folder name" } else { "Name" })
                                    .h_10(),
                            ),
                    )
                    .when_some(inline, |row, hint| {
                        row.child(div().flex_1().min_w_0().child(hint))
                    })
                    .child(
                        Button::new("cancel")
                            .secondary_action()
                            .label("Cancel")
                            .on_click(cx.listener(|v, _, w, cx| v.close_collection(w, cx))),
                    )
                    .child(
                        Button::new(if smart { "save-folder" } else { "submit" })
                            .main_action()
                            .label(if smart {
                                "Save folder"
                            } else if form.assign.is_empty() {
                                "Create"
                            } else if form.kind == Kind::Tag {
                                "Create and tag"
                            } else {
                                "Create and move"
                            })
                            .unavailable(state.busy || state.revoking)
                            .on_click(cx.listener(|v, _, w, cx| v.create_collection(w, cx))),
                    ),
            )
            .children(below)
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

    fn selected_ids(&self) -> Vec<String> {
        self.ids()
            .filter(|id| self.selection.ids().contains(*id))
            .map(str::to_owned)
            .collect()
    }

    fn archive_selection(&self, ids: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        let value = !self
            .results
            .as_ref()
            .unwrap()
            .index
            .shelf(&self.query.base)
            .archived;
        let title = if value {
            "Archive"
        } else {
            "Return from Archive"
        };
        let effect = if value {
            "Exclude from Update and daily sync without deleting them from Komoot."
        } else {
            "Include in Update and daily sync again."
        };
        self.prompt(
            Prompt {
                title,
                action: title,
                danger: false,
            },
            format!(
                "{} route{} · {effect}",
                ids.len(),
                if ids.len() == 1 { "" } else { "s" }
            ),
            [],
            window,
            cx,
            move |v, [], cx| {
                v.controller.update(cx, |c, cx| {
                    c.organize(
                        Edit::Archive {
                            ids: ids.clone(),
                            value,
                        },
                        cx,
                    )
                });
                Ok(())
            },
        );
    }

    pub(super) fn selection_actions(
        &self,
        wide: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let bar = div()
            .id("selection-actions")
            .test_support()
            .flex()
            .gap(px(8.));
        if !wide {
            return bar.child(self.organize(Menu::Selection, true, cx));
        }
        let state = self.controller.read(cx);
        let archived = self
            .results
            .as_ref()
            .unwrap()
            .index
            .shelf(&self.query.base)
            .archived;
        bar.child(self.organize(Menu::Tag, true, cx))
            .child(self.organize(Menu::Move, true, cx))
            .child(
                Button::new("archive-selection")
                    .command()
                    .px(px(13.))
                    .icon(IconName::Archive)
                    .label(if archived {
                        "Return from Archive"
                    } else {
                        "Archive"
                    })
                    .disabled(state.busy)
                    .on_click(
                        cx.listener(|v, _, w, cx| v.archive_selection(v.selected_ids(), w, cx)),
                    ),
            )
            .child(
                Button::new("export-selection")
                    .track_focus(&self.ops.export)
                    .command()
                    .px(px(13.))
                    .icon(IconName::ArrowDown)
                    .label("Export GPX")
                    .disabled(state.busy)
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.preview_intent(
                            Intent::ChooseFolder(v.selected_ids()),
                            &v.ops.export.clone(),
                            w,
                            cx,
                        )
                    })),
            )
    }

    pub(super) fn organize(
        &self,
        group: Menu,
        wide: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        let state = self.controller.read(cx);
        let (id, label, icon) = match group {
            Menu::Collections => ("organize", "Organize", IconName::FolderPlus),
            Menu::Selection => ("selection-menu", "Actions", IconName::FolderPlus),
            Menu::Tag => ("tag-selection", "Tag", IconName::Tag),
            Menu::Move => ("move-selection", "Move", IconName::Folder),
        };
        Button::new(id)
            .command()
            .when(matches!(group, Menu::Tag | Menu::Move), |b| b.px(px(13.)))
            .icon(icon)
            .accessibility_label(if group == Menu::Selection { "Selection actions" } else { label })
            .tooltip(label)
            .when(wide, |b| b.label(label))
            .disabled(state.busy || state.index.is_none())
            .dropdown_menu(move |mut menu, _, cx| {
                let Some(view) = owner.upgrade() else { return menu };
                let v = view.read(cx);
                let Some(s) = v.controller.read(cx).snapshot() else { return menu };
                let assign = group != Menu::Collections;
                for (title, kind) in [("New folder", Kind::Folder), ("New tag", Kind::Tag)] {
                    if (group == Menu::Tag && kind != Kind::Tag) || (group == Menu::Move && kind != Kind::Folder) {
                        continue;
                    }
                    let owner = owner.clone();
                    let label = if !assign { title } else if kind == Kind::Tag { "Apply a new tag" } else { "Move to a new folder" };
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, w, cx| {
                        let kind = kind.clone();
                        let _ = owner.update(cx, |v, cx| {
                            if !assign || !v.selection.ids().is_empty() {
                                v.new_collection(title, kind, assign, w, cx)
                            }
                        });
                    }));
                }
                if group == Menu::Collections
                    && let Some(col) = s.organization.collections.iter().find(|c| c.id == v.query.base)
                {
                    for label in ["Rename collection", "Replace smart filters", "Remove collection"] {
                        if label == "Replace smart filters" && col.kind != Kind::Smart {
                            continue;
                        }
                        let col = col.clone();
                        let owner = owner.clone();
                        menu = menu.item(PopupMenuItem::new(label).on_click(move |_, w, cx| {
                            let col = col.clone();
                            let _ = owner.update(cx, |v, cx| {
                                let id = col.id.clone();
                                let mut query = col.query.clone();
                                if label == "Remove collection" {
                                    v.prompt(
                                        Prompt {
                                            title: label,
                                            action: "Remove",
                                            danger: true,
                                        },
                                        format!("Remove {} and its assignments. Routes stay in your library.", col.name),
                                        [],
                                        w,
                                        cx,
                                        move |v, [], cx| v.save_collection(Edit::Delete { id: id.clone() }, cx),
                                    );
                                } else {
                                    if let Some(q) = &mut query
                                        && label == "Replace smart filters"
                                    {
                                        *q = Query {
                                            base: q.base.clone(),
                                            ..v.query.clone()
                                        };
                                    }
                                    v.prompt(
                                        Prompt {
                                            title: label,
                                            action: "Save",
                                            danger: false,
                                        },
                                        if label == "Rename collection" {
                                            "Change the name in Routesmith. Routes and assignments stay the same."
                                        } else {
                                            "Replace the saved criteria with the current search and filters. The original source collection stays the same."
                                        },
                                        [("Name", col.name.clone(), false)],
                                        w,
                                        cx,
                                        move |v, [name], cx| {
                                            v.save_collection(
                                                Edit::Change {
                                                    id: id.clone(),
                                                    name,
                                                    query: query.clone(),
                                                },
                                                cx,
                                            )
                                        },
                                    );
                                }
                            });
                        }));
                    }
                }
                if group == Menu::Collections {
                    return menu;
                }
                let ids = v.selected_ids();
                if ids.is_empty() {
                    return menu;
                }
                menu = menu.separator();
                let archive = !v.results.as_ref().unwrap().index.shelf(&v.query.base).archived;
                let title = if archive { "Archive" } else { "Return from Archive" };
                let add_action = |label: String, make: Box<dyn Fn(Vec<String>) -> Edit>| {
                    let owner = owner.clone();
                    let snapshot = s.clone();
                    let selected = v.selection.ids().clone();
                    PopupMenuItem::new(label).on_click(move |_, w, cx| {
                        let _ = owner.update(cx, |v, cx| {
                            if v.selection.ids() != &selected || v.controller.read(cx).snapshot().is_none_or(|s| !Arc::ptr_eq(s, &snapshot)) {
                                return;
                            }
                            match make(v.selected_ids()) {
                                Edit::Archive { ids, .. } => v.archive_selection(ids, w, cx),
                                edit => v.controller.update(cx, |c, cx| c.organize(edit, cx)),
                            }
                        });
                    })
                };
                if group == Menu::Selection {
                    menu = menu.item(add_action(
                        format!("{title} {} route{}", ids.len(), if ids.len() == 1 { "" } else { "s" }),
                        Box::new(move |ids| Edit::Archive { ids, value: archive }),
                    ));
                }
                if group != Menu::Tag {
                    let destinations = std::iter::once((None, "No folder")).chain(
                        s.organization.collections.iter().filter(|c| c.kind == Kind::Folder)
                            .map(|c| (Some(&c.id), c.name.as_str()))
                    );
                    for (folder, name) in destinations {
                        let snapshot = s.clone();
                        let target = folder.cloned();
                        let changes = move |id: &String| snapshot.organization.assignments.get(id).and_then(|a| a.folder.as_ref()) != target.as_ref();
                        if ids.iter().any(&changes) {
                            let folder = folder.cloned();
                            menu = menu.item(add_action(format!("Move to {name}"), Box::new(move |mut ids| {
                                ids.retain(&changes);
                                Edit::Move { ids, folder: folder.clone() }
                            })));
                        }
                    }
                }
                if group != Menu::Move {
                    for tag in s.organization.collections.iter().filter(|c| c.kind == Kind::Tag) {
                        for add in [true, false] {
                            let snapshot = s.clone();
                            let key = tag.id.clone();
                            let changes = move |id: &String| snapshot.organization.assignments.get(id).is_some_and(|a| a.tags.contains(&key)) != add;
                            if ids.iter().any(&changes) {
                                let verb = if add { "Add" } else { "Remove" };
                                let id = tag.id.clone();
                                menu = menu.item(add_action(format!("{verb} tag {}", tag.name),
                                    Box::new(move |mut ids| {
                                        ids.retain(&changes);
                                        Edit::Tag { ids, tag: id.clone(), add }
                                    })));
                            }
                        }
                    }
                }
                if group != Menu::Selection {
                    return menu;
                }
                let owner = owner.clone();
                let snapshot = s.clone();
                let selected = v.selection.ids().clone();
                menu.item(PopupMenuItem::new(format!("Export {} GPX", ids.len())).on_click(move |_, w, cx| {
                    let _ = owner.update(cx, |v, cx| {
                        if v.selection.ids() == &selected && v.controller.read(cx).snapshot().is_some_and(|s| Arc::ptr_eq(s, &snapshot)) {
                            v.preview_intent(Intent::ChooseFolder(ids.clone()), &v.trigger.clone(), w, cx)
                        }
                    });
                }))
            })
    }
}
