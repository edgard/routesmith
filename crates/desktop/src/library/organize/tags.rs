use super::*;
use gpui_kit::component::checkbox::Checkbox;
use std::{cell::RefCell, collections::BTreeMap};

impl Library {
    pub(super) fn tag_picker(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = self.controller.read(cx).snapshot().cloned() else {
            return;
        };
        let selected = self.selection.ids().clone();
        let n = selected.len();
        if n == 0 {
            return;
        }
        let org = &snapshot.organization;
        let mut counts = BTreeMap::new();
        for id in selected.iter() {
            if let Some(a) = org.assignments.get(id) {
                for tag in &a.tags {
                    *counts.entry(tag).or_insert(0usize) += 1;
                }
            }
        }
        let rows: Vec<_> = org
            .collections
            .iter()
            .filter(|c| c.kind == Kind::Tag)
            .map(|c| {
                let count = counts.get(&c.id).copied().unwrap_or_default();
                (c.id.clone(), c.name.clone(), count)
            })
            .collect();
        let changes = Rc::new(RefCell::new(BTreeMap::<String, bool>::new()));
        let draft = changes.clone();
        let error = Rc::new(RefCell::new(None::<String>));
        let issue = error.clone();
        self.notice("LIBRARY   /   ORGANIZE",format!("Tag {n} route{}",if n==1 {""}else{"s"}),move |cx| {
            let mut list = div().flex().flex_col().gap(px(14.)).child("Mixed tags stay as they are unless you change them.");
            for (id,name,count) in &rows {
                let key = id.clone();
                let initial = if *count == 0 {Some(false)} else if *count == n {Some(true)} else {None};
                let value = draft.borrow().get(id).copied().or(initial);
                let label = format!("{name} · {}",match value {Some(true)=>"All".to_owned(),Some(false)=>"None".to_owned(),None=>format!("Some ({count} of {n})")});
                let edits = draft.clone();
                list = list.child(Checkbox::new(format!("tag-choice-{id}")).label(label.clone()).accessibility_label(label)
                    .checked(value == Some(true)).indeterminate(value.is_none()).on_change(cx.listener(move |_,_,w,cx| {
                        // Mixed → all → none → original mixed. Untouched rows have no intent.
                        let next = match value { None=>Some(true),Some(true)=>Some(false),Some(false) if initial.is_none()=>None,_=>Some(true) };
                        let mut edits = edits.borrow_mut();
                        if let Some(add) = next.filter(|_| next != initial) { edits.insert(key.clone(),add); } else { edits.remove(&key); }
                        w.refresh(); cx.notify();
                    })));
            }
            list.when_some(issue.borrow().clone(),|d,message|d.child(prompt::feedback("tag-error",message)))
        },move |cx| {
            let changes = changes.clone();
            let selected = selected.clone();
            let snapshot = snapshot.clone();
            let error = error.clone();
            let unchanged = changes.borrow().is_empty();
            sheet_footer().child(style::dismiss("Cancel"))
                .child(Button::new("create-tag").inline_action().label("Apply a new tag").disabled(!unchanged).on_click(cx.listener(|v,_,w,cx| {
                    w.close_dialog(cx); v.new_collection("New tag",Kind::Tag,true,w,cx);
                })))
                .child(Button::new("apply-tags").main_action().label("Apply tags").disabled(unchanged).on_click(cx.listener(move |v,_,w,cx| {
                    let state = v.controller.read(cx);
                    if state.busy || state.revoking || !Arc::ptr_eq(v.selection.ids(),&selected) || state.snapshot().is_none_or(|s| !Arc::ptr_eq(&snapshot,s)) {
                        *error.borrow_mut() = Some("The library or selection changed. Cancel and review the current tags.".into()); w.refresh(); return;
                    }
                    let edit = Edit::Tags {ids:v.selected_ids(),changes:changes.borrow().clone()};
                    w.close_dialog(cx);
                    v.controller.update(cx,|c,cx| c.organize(edit,cx));
                })))
        },w,cx);
    }
}
