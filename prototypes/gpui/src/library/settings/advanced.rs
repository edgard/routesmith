use super::{Fields, Home, Preferences, Snapshot};
use crate::library::*;
use routesmith_domain::library::fold;

fn home(value: &str, radius: u8) -> Result<Option<Home>, String> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let key = fold(value);
    let towns: Vec<Vec<serde_json::Value>> =
        serde_json::from_str(include_str!("../../../assets/towns.json")).unwrap();
    let mut found = Vec::new();
    for row in &towns {
        let name = row[0].as_str().unwrap();
        let label = format!("{name}, {}", row[1].as_str().unwrap());
        if fold(name) == key
            || fold(&label) == key
            || row
                .get(4)
                .and_then(|v| v.as_str())
                .is_some_and(|alias| fold(alias) == key)
        {
            let unique = towns.iter().filter(|t| t[0] == name).count() == 1;
            found.push(Home {
                name: if unique { name.into() } else { label },
                lat: row[2].as_f64().unwrap(),
                lon: row[3].as_f64().unwrap(),
                radius,
            });
        }
    }
    if found.len() > 1 {
        return Err(format!(
            "Choose a region · {}",
            found
                .iter()
                .map(|h| h.name.as_str())
                .collect::<Vec<_>>()
                .join(" or ")
        ));
    }
    if !found.is_empty() {
        return Ok(found.pop());
    }
    if value.len() <= 120
        && let Some((lat, lon)) = value.split_once(',')
        && let (Ok(lat), Ok(lon)) = (lat.trim().parse::<f64>(), lon.trim().parse::<f64>())
        && lat.abs() <= 90.
        && lon.abs() <= 180.
    {
        return Ok(Some(Home {
            name: value.into(),
            lat,
            lon,
            radius,
        }));
    }
    Err("Enter a known town or latitude, longitude.".into())
}

fn rate(value: &str) -> Result<Option<f64>, String> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.)
        .map(Some)
        .ok_or("Enter a nonnegative price or leave blank.".into())
}

impl Library {
    pub(super) fn home_button(&self, fields: Fields, disabled: bool, cx: &Context<Self>) -> Button {
        Button::new("choose-home")
            .label("Choose home…")
            .disabled(disabled)
            .on_click(cx.listener(move |v, _, window, cx| {
                let Fields::Browsing { home: previous, .. } = &fields else {
                    return;
                };
                let before = fields.clone();
                v.prompt(
                    Prompt {
                        title: "Near home",
                        action: "Use location",
                        danger: false,
                    },
                    "Offline town search or latitude, longitude. Clear the field to remove home.",
                    [(
                        "Town or coordinates",
                        previous
                            .as_ref()
                            .map(|h| h.name.clone())
                            .unwrap_or_default(),
                        false,
                    )],
                    window,
                    cx,
                    move |v, [value], cx| {
                        let mut next = before.clone();
                        if let Fields::Browsing { home: current, .. } = &mut next {
                            *current = home(&value, current.as_ref().map_or(10, |h| h.radius))?;
                        }
                        v.edit_form(next, cx);
                        Ok(())
                    },
                )
            }))
    }

    fn save_section(
        &self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Preferences),
    ) -> Result<(), String> {
        let mut next = self
            .controller
            .read(cx)
            .snapshot()
            .unwrap()
            .preferences
            .clone();
        edit(&mut next);
        next.validate()?;
        self.controller
            .update(cx, |c, cx| c.save_preferences(|p| *p = next, cx));
        Ok(())
    }

    pub(super) fn data_controls(
        &self,
        s: &Snapshot,
        disabled: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div().py(px(16.)).child(format!("Library · {}\nCache · {} · {} bytes",s.data,s.cache,s.bytes))
        .child(self.backup_buttons(disabled,cx))
        .child(Button::new("clear-cache").label("Clear cached downloads…").disabled(disabled||s.bytes==0)
            .on_click(cx.listener(|v,_,w,cx|v.prompt(Prompt{title:"Clear cached downloads?",action:"Clear cache",danger:true},"This clears downloads for all accounts. Refresh to reload from Komoot. Organization, preferences and History stay on this Mac.",[],w,cx,|v,[],cx|{
                v.controller.update(cx,|c,cx|c.write(cx,|d,s|d.clear(s))); Ok(())
            }))))
    }

    pub(in crate::library) fn advanced(&self, cx: &Context<Self>) -> impl IntoElement {
        let state = self.controller.read(cx);
        let busy = state.busy;
        let prefs = &state.snapshot().unwrap().preferences;
        let sharing = prefs.private_points;
        let rate_text = |r: Option<f64>| r.map(|n| n.to_string()).unwrap_or_default();
        div().flex().flex_wrap().gap(px(8.))
         .child(Button::new("models").label("Models and pricing…").disabled(busy)
            .on_click(cx.listener(move |v,_,w,cx|{
                let p=&v.controller.read(cx).snapshot().unwrap().preferences;
                v.prompt(Prompt{title:"Models and pricing",action:"Save models",danger:false},"USD per million tokens. Leave an override blank to use provider defaults.",[("Model",p.model.clone(),false),("Title analyst",p.analyst.clone(),false),
                   ("Input rate",rate_text(p.input_rate),false),("Output rate",rate_text(p.output_rate),false),
                   ("Analyst input",rate_text(p.analyst_input),false),("Analyst output",rate_text(p.analyst_output),false)],w,cx,|v,[model,analyst,i,o,ai,ao],cx|{
                      let rates=(rate(&i)?,rate(&o)?,rate(&ai)?,rate(&ao)?);
                      v.save_section(cx,|p|{
                          p.model=model;p.analyst=analyst;
                          (p.input_rate,p.output_rate,p.analyst_input,p.analyst_output)=rates;
                      })
                  })
            })))
         .child(Button::new("destinations").label("Service addresses…").disabled(busy)
            .on_click(cx.listener(|v,_,w,cx|{
                let p=&v.controller.read(cx).snapshot().unwrap().preferences;
                v.prompt(Prompt{title:"Service addresses",action:"Allow and save",danger:false},"Allow route data to the AI service, map queries to Overpass and identifiers to Wikidata. Reverse geocoding shares precise route points. Public Nominatim cannot receive non-public points. Private points require separate consent for a custom address. Use HTTPS without secrets. Changes can pause daily sync. Leave geocoding blank to disable.",[("AI endpoint",p.ai.clone(),false),("Overpass",p.overpass.clone(),false),("Wikidata",p.wikidata.clone(),false),("User agent",p.agent.clone(),false),("Reverse geocoder",p.geocoder.clone(),false)],w,cx,|v,[ai,overpass,wikidata,agent,geocoder],cx|{
                      v.save_section(cx,|p|{
                          if p.geocoder!=geocoder{p.private_points=false}
                          (p.ai,p.overpass,p.wikidata,p.agent,p.geocoder)=(ai,overpass,wikidata,agent,geocoder);
                      })
                  })
            })))
         .child(Button::new("private-points").label(if sharing{"Stop private point sharing…"}else{"Share private points…"}).disabled(busy||prefs.geocoder.is_empty())
            .on_click(cx.listener(move |v,_,w,cx|{
                let p=&v.controller.read(cx).snapshot().unwrap().preferences;
                v.prompt(Prompt{title:"Private route points",action:if sharing{"Stop sharing"}else{"Allow private points"},danger:!sharing},format!("Reverse geocoder · {}. Private coordinates can disclose where you ride.",p.geocoder),[],w,cx,
                   move |v,[],cx|v.save_section(cx,|p|p.private_points= !sharing))
            })))
    }

    pub(super) fn schedule_controls(
        &self,
        s: &Snapshot,
        fields: &Fields,
        disabled: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let schedule = &s.schedule;
        let Fields::Automatic { time, .. } = fields else {
            unreachable!()
        };
        let draft = fields.clone();
        let pending = fields != &Fields::saved(&s.preferences, true);
        let before = time.clone();
        let mut controls = div().flex().flex_wrap().gap(px(8.)).child(
            Button::new("time")
                .label(format!("Local time · {time}"))
                .disabled(disabled)
                .on_click(cx.listener(move |v, _, w, cx| {
                    let draft = draft.clone();
                    v.prompt(
                        Prompt {
                            title: "Daily sync time",
                            action: "Use time",
                            danger: false,
                        },
                        "Saving a time change pauses daily sync until you enable it again.",
                        [("HH:MM", before.clone(), false)],
                        w,
                        cx,
                        move |v, [time], cx| {
                            let mut prefs = v
                                .controller
                                .read(cx)
                                .snapshot()
                                .unwrap()
                                .preferences
                                .clone();
                            prefs.time = time.clone();
                            prefs.validate()?;
                            let mut next = draft.clone();
                            if let Fields::Automatic { time: slot, .. } = &mut next {
                                *slot = time
                            }
                            v.edit_form(next, cx);
                            Ok(())
                        },
                    )
                })),
        );
        for enable in [true, false] {
            if enable && schedule.enabled {
                continue;
            }
            let label = if enable {
                "Enable daily sync"
            } else {
                "Remove daily sync"
            };
            controls=controls.child(Button::new(label).label(label).disabled(disabled||(enable&&(!schedule.available||pending)))
                .on_click(cx.listener(move |v,_,w,cx|{
                    let s=v.controller.read(cx).snapshot().unwrap();
                    let detail=if enable{format!("At {} local time the worker automatically updates all active routes using saved categories. Paid calls and permitted deletions can occur while the window is closed. Automatic deletion · {}. {}",s.preferences.time,s.policy.enabled,crate::controller::disclosure(s,[s.preferences.titles,s.preferences.descriptions,s.preferences.stops]))}else{"Remove the local registration. Deletion permission is managed separately.".into()};
                    v.prompt(Prompt{title:label,action:label,danger:true},detail,[],w,cx,move |v,[],cx|{v.controller.update(cx,|c,cx|c.write(cx,move |d,s|d.schedule(s,enable)));Ok(())})
                })));
        }
        div()
            .py(px(10.))
            .child(format!(
                "Daily sync · {} · {} · Next {} · Last {}",
                schedule.state,
                schedule.message,
                schedule.next.as_deref().unwrap_or("—"),
                schedule.latest.as_deref().unwrap_or("—")
            ))
            .child(controls)
    }
}

#[test]
fn offline_lookup_and_price_overrides() {
    assert_eq!(home("Lodz", 5).unwrap().unwrap().name, "Łódź");
    assert_eq!(home("Warsaw", 20).unwrap().unwrap().name, "Warszawa");
    assert!(home("London", 10).unwrap_err().contains("Ontario"));
    assert_eq!(
        home("London, England, UK", 10).unwrap().unwrap().lon,
        -0.128
    );
    assert!(home("91, 0", 10).is_err());
    assert_eq!(home("12, -1", 50).unwrap().unwrap().radius, 50);
    assert_eq!(rate(""), Ok(None));
    assert_eq!(rate("0"), Ok(Some(0.)));
    for bad in ["-1", "NaN", "inf", "oops"] {
        assert!(rate(bad).is_err());
    }
}
