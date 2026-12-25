use super::{Home, Preferences, Snapshot};
use crate::library::*;
use routesmith_domain::library::fold;

fn daily_policy(fields: [bool; 3], deletion: bool) -> String {
    let mut lines = ["Titles", "Descriptions", "Stops"]
        .into_iter()
        .zip(fields)
        .map(|(name, on)| format!("{name}: {}", if on { "automatic" } else { "off" }))
        .collect::<Vec<_>>();
    lines.push(
        if deletion {
            "Older exact copies can be permanently deleted."
        } else {
            "Automatic deletion is off."
        }
        .into(),
    );
    lines.join("\n")
}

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
    pub(in crate::library) fn setup_home(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.controller.read(cx).snapshot() else {
            return;
        };
        let radius = if s.preferences.imperial {
            "6.2 mi"
        } else {
            "10 km"
        };
        self.prompt(
            Prompt { title: "Near home", action: "Save home", danger: false },
            format!("Show routes passing within {radius} of this location. Search offline by town or enter latitude, longitude. Adjust the radius in Settings."),
            [("Town or coordinates", String::new(), false)], w, cx,
            |v, [value], cx| {
                let location = home(&value, 10)?.ok_or("Enter a town or coordinates.")?;
                v.save_section(cx, |p| p.home = Some(location))
            },
        );
    }

    pub(super) fn home_button(
        &self,
        previous: Option<&Home>,
        disabled: bool,
        cx: &Context<Self>,
    ) -> Button {
        let location = previous.map_or_else(|| "Choose home".into(), |h| h.name.clone());
        Button::new("choose-home")
            .w(text_units(220.))
            .h(px(40.))
            .rounded(px(9.))
            .border_1()
            .border_color(rgb(RULE))
            .accessibility_label("Choose home")
            .child(div().flex_1().truncate().child(location))
            .disabled(disabled)
            .on_click(cx.listener(move |v, _, window, cx| {
                let previous = v
                    .controller
                    .read(cx)
                    .snapshot()
                    .unwrap()
                    .preferences
                    .home
                    .as_ref();
                let radius = previous.map_or(10, |h| h.radius);
                v.prompt(
                    Prompt {
                        title: "Near home",
                        action: "Save home",
                        danger: false,
                    },
                    "Offline town search or latitude, longitude. Clear the field to remove home.",
                    [(
                        "Town or coordinates",
                        previous.map(|h| h.name.clone()).unwrap_or_default(),
                        false,
                    )],
                    window,
                    cx,
                    move |v, [value], cx| {
                        let location = home(&value, radius)?;
                        v.save_section(cx, |p| p.home = location)
                    },
                )
            }))
    }

    pub(in crate::library) fn save_section(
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
        height: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        use super::controls::{compact_row, section};
        let path = s.data.clone();
        let service = self.controller.read(cx);
        let bytes = service
            .cache_bytes
            .as_ref()
            .map_or(Some(s.bytes), |n| n.as_ref().ok().copied());
        let size = match bytes {
            _ if service.measuring_cache.is_some() => "Checking downloads…".into(),
            None => "Size unavailable".into(),
            Some(n) if n < 1_000_000 => format!("{} kB", n / 1000),
            Some(n) => format!("{:.1} MB", n as f64 / 1e6),
        };
        div()
            .child(div().flex().items_center().justify_between().child(section("On this device")).child(self.backup_buttons(disabled, cx)))
            .child(compact_row(
                "Library organization",
                format!("Account {} · Only folders, smart folders, tags, favorites and Archive. No routes or logins.", s.account),
                Button::new("open-library").inline_action().label("Show data folder").tooltip(path.clone()).on_click(move |_, _, cx| cx.reveal_path(std::path::Path::new(&path))),
            ).min_h(px(height)))
            .child(compact_row(
                "Downloaded data",
                format!("{size} · Cached GPX files, route data and street maps for all accounts on this device."),
                Button::new("clear-cache").inline_action().tooltip(s.cache.clone()).label("Clear downloads").disabled(disabled || service.measuring_cache.is_some() || bytes.unwrap_or_default() == 0).on_click(cx.listener(move |v, _, w, cx| {
                    let Some(current) = v.controller.read(cx).snapshot() else { return };
                    let Some(reviewed) = bytes else {return};
                    let version = (current.account.clone(), current.version.clone(), reviewed);
                    let focus = cx.focus_handle();
                    let initial = focus.clone();
                    v.notice(
                        "SETTINGS   /   ON THIS DEVICE",
                        format!("Clear {size} of downloads?"),
                        |_| {
                            div()
                                .child("Remove cached GPX files, route data and street maps for all accounts. Refresh to download them again from Komoot.")
                                .child(style::detail_line("What stays", "Your routes in Komoot, folders, tags, favorites, logins, permissions, preferences, History and backups are kept."))
                        },
                        move |cx| {
                            let version = version.clone();
                            sheet_footer().child(Button::new("cancel").track_focus(&focus).secondary_action().label("Cancel").on_click(|_, w, cx| w.close_dialog(cx))).child(Button::new("submit").main_action().label("Clear downloads").on_click(cx.listener(move |v, _, w, cx| {
                                w.close_dialog(cx);
                                v.controller.update(cx, |c, cx| {
                                    if c.busy || c.revoking || c.measuring_cache.is_some() || c.snapshot().is_none_or(|s| s.account != version.0 || s.version != version.1 || c.cache_bytes.as_ref().map_or(Some(s.bytes), |n| n.as_ref().ok().copied()) != Some(version.2)) {
                                        c.error = Some("Downloads changed. Review the current size and try again.".into());
                                        cx.notify();
                                        return;
                                    }
                                    c.tiles.stop_online(cx);
                                    c.write(cx, move |d, s| d.clear_reviewed(s,reviewed))
                                })
                            })))
                        },
                        w,
                        cx,
                    );
                    w.focus(&initial, cx);
                })),
            ).min_h(px(height)))
            .child(compact_row("Changes and recovery", "Review verified edits and restore earlier titles, descriptions or stops.", Button::new("view-history").inline_action().label("View history").on_click(cx.listener(|v, _, w, cx| v.navigate(Page::History, w, cx)))).min_h(px(height)))
    }

    pub(in crate::library) fn pricing_button(&self, busy: bool, cx: &Context<Self>) -> Button {
        Button::new("models")
            .inline_action()
            .label("Analyst and pricing")
            .disabled(busy)
            .on_click(cx.listener(|v, _, w, cx| {
                let rate_text = |r: Option<f64>| r.map(|n| n.to_string()).unwrap_or_default();
                let p = &v.controller.read(cx).snapshot().unwrap().preferences;
                v.prompt(
                    Prompt { title: "Analyst and pricing", action: "Save overrides", danger: false },
                    "Optional title analyst and USD rates per million tokens. Blank rates make estimates unavailable for that model. Enter 0 only for a free rate. Changing the analyst can pause daily sync.",
                    [
                        ("Title analyst", p.analyst.clone(), false),
                        ("Input rate", rate_text(p.input_rate), false),
                        ("Output rate", rate_text(p.output_rate), false),
                        ("Analyst input", rate_text(p.analyst_input), false),
                        ("Analyst output", rate_text(p.analyst_output), false),
                    ],
                    w,
                    cx,
                    |v, [analyst, i, o, ai, ao], cx| {
                        let rates = (rate(&i)?, rate(&o)?, rate(&ai)?, rate(&ao)?);
                        v.save_section(cx, |p| {
                            p.analyst = analyst;
                            (p.input_rate, p.output_rate, p.analyst_input, p.analyst_output) = rates;
                        })
                    },
                )
            }))
    }

    pub(in crate::library) fn advanced(&self, cx: &Context<Self>) -> impl IntoElement {
        let state = self.controller.read(cx);
        let busy = state.busy;
        let prefs = &state.snapshot().unwrap().preferences;
        let sharing = prefs.private_points;
        let can_share = Preferences {
            private_points: true,
            ..prefs.clone()
        }
        .validate()
        .is_ok();
        use super::controls::row;
        div()
            .child(row(
                "Maps and location sharing",
                "Overpass, Wikidata and optional reverse geocoding.",
                Button::new("destinations").inline_action().label("Service addresses").disabled(busy).on_click(cx.listener(|v, _, w, cx| {
                    let p = &v.controller.read(cx).snapshot().unwrap().preferences;
                    v.prompt(
                        Prompt { title: "Service addresses", action: "Allow and save", danger: false },
                        "Send map queries to Overpass and identifiers to Wikidata. Reverse geocoding shares precise route points. Public Nominatim cannot receive non-public points. Private points require separate consent for a custom address. Use HTTPS without secrets. Changes can pause daily sync. Leave geocoding blank to disable.",
                        [("Overpass", p.overpass.clone(), false), ("Wikidata", p.wikidata.clone(), false), ("User agent", p.agent.clone(), false), ("Reverse geocoder", p.geocoder.clone(), false)],
                        w,
                        cx,
                        |v, [overpass, wikidata, agent, geocoder], cx| {
                            v.save_section(cx, |p| {
                                if p.geocoder != geocoder {
                                    p.private_points = false
                                }
                                (p.overpass, p.wikidata, p.agent, p.geocoder) = (overpass, wikidata, agent, geocoder);
                            })
                        },
                    )
                })),
            ))
            .child(row(
                "Private locations",
                if prefs.geocoder.is_empty() {
                    "Off. Set a custom reverse geocoder in Service addresses to share private points."
                } else if !can_share {
                    "Off. This service cannot receive private route points."
                } else if sharing {
                    "On. The reverse geocoder receives precise points from private routes."
                } else {
                    "Off. Sharing precise route points can reveal private rides."
                },
                Button::new("private-points").inline_action().label(if sharing { "Stop private point sharing" } else { "Share private points" }).disabled(busy || (!sharing && !can_share)).on_click(cx.listener(move |v, _, w, cx| {
                    let p = &v.controller.read(cx).snapshot().unwrap().preferences;
                    v.prompt(
                        Prompt {
                            title: "Private route points",
                            action: if sharing { "Stop sharing" } else { "Allow private points" },
                            danger: !sharing,
                        },
                        format!("Reverse geocoder · {}. Private coordinates can disclose where you ride.", p.geocoder),
                        [],
                        w,
                        cx,
                        move |v, [], cx| v.save_section(cx, |p| p.private_points = !sharing),
                    )
                })),
            ))
    }

    pub(super) fn schedule_controls(
        &self,
        s: &Snapshot,
        disabled: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let schedule = &s.schedule;
        let service = self.controller.read(cx);
        let checking = service.daily_pending || service.busy;
        let time = &s.preferences.time;
        let mut controls = div().flex().items_center().flex_wrap().gap(px(8.)).child(
            Button::new("time")
                .inline_action()
                .label(format!("Local time · {time}"))
                .tooltip("Change daily sync time")
                .disabled(disabled)
                .on_click(cx.listener(move |v, _, w, cx| {
                    let before = v.controller.read(cx).snapshot().unwrap().preferences.time.clone();
                    v.prompt(
                        Prompt {
                            title: "Daily sync time",
                            action: "Save time",
                            danger: false,
                        },
                        if v.controller.read(cx).snapshot().is_some_and(|s| s.schedule.enabled) {
                            "Saving a time change pauses daily sync until you enable it again."
                        } else {
                            "Enter a local time in 24-hour format. Saving it won’t enable daily sync."
                        },
                        [("HH:MM", before, false)],
                        w,
                        cx,
                        |v, [time], cx| v.save_section(cx, |p| p.time = time),
                    )
                })),
        );
        let details = div().flex().items_center().justify_between()
            .child(super::controls::section("Daily updates")).child(
            Button::new("schedule-details")
                .inline_action()
                .label("Schedule details")
                .on_click(cx.listener(|v, _, w, cx| {
                    let controller = v.controller.clone();
                    let actions = controller.clone();
                    controller.update(cx, Controller::inspect_daily);
                    let checked = std::rc::Rc::new(std::cell::Cell::new(false));
                    let refresh = checked.clone();
                    let Some(s) = controller.read(cx).snapshot() else { return };
                    v.notice(
                        format!("DAILY SYNC   /   ACCOUNT {}", s.account),
                        "Daily sync",
                        move |cx| {
                            let service = controller.read(cx);
                            let Some(s) = service.snapshot() else { return div() };
                            let schedule = &s.schedule;
                            let p = &s.preferences;
                            let activity = format!(
                                "{} local time · {} · {}", p.time,
                                schedule.next.as_deref().filter(|_| !service.busy && !service.daily_pending && service.error.is_none()).map_or_else(|| "No next run".into(), |next| format!("Next {next}")),
                                schedule.latest.as_deref().map_or_else(|| "No recent run".into(), |last| format!("Last {last}"))
                            );
                            let registration = service.error.as_deref().filter(|_| checked.get()).unwrap_or(if service.busy || service.daily_pending {
                                "Checking this device"
                            } else {
                                &schedule.message
                            });
                            let deletion = if service.deletion_enabled() {
                                "Allowed. Daily sync can permanently remove older exact copies even when all edit categories are off."
                            } else {
                                "Off. Enabling daily sync does not grant deletion permission."
                            };
                            let provider = if p.titles {
                                format!("{} · {}. Requests may incur charges.", p.ai, p.ai_models())
                            } else {
                                "Titles are off. Daily sync won’t make AI requests.".into()
                            };
                            div()
                                .child("Daily sync checks all active routes, including private rides, and applies enabled edits without review. Library filters don’t apply. This device must be on and signed in.")
                                .child(style::detail_line("Device registration", registration.to_owned())
                                    .id("schedule-state").test_support().role(gpui_kit::Role::Status).aria_label(registration.to_owned()))
                                .child(style::detail_line("AI provider", provider))
                                .child(style::detail_line("Saved time and activity", activity))
                                .child(style::detail_line("Separate deletion permission", deletion))
                        },
                        move |cx| {
                            let service = actions.read(cx);
                            let refresh = refresh.clone();
                            sheet_footer().child(style::dismiss("Close")).child(
                                Button::new("check-again")
                                    .main_action()
                                    .label("Refresh status")
                                    .unavailable(service.busy || service.revoking)
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        refresh.set(true);
                                        v.controller.update(cx, Controller::reload);
                                    })),
                            )
                        },
                        w,
                        cx,
                    )
                })),
        );
        for enable in [true, false] {
            if (enable && schedule.enabled)
                || (!enable
                    && matches!(schedule.state.as_str(), "off" | "unavailable")
                    && schedule.revision.is_none())
            {
                continue;
            }
            let label = if enable {
                "Enable daily sync"
            } else if schedule.enabled {
                "Turn off daily sync"
            } else {
                "Remove schedule"
            };
            controls = controls.child(
                Button::new(label)
                    .inline_action()
                    .label(label)
                    .disabled(disabled || checking || (enable && !schedule.available))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        let service = v.controller.read(cx);
                        let s = service.snapshot().unwrap();
                        let detail = if enable {
                            let fields = [s.preferences.titles, s.preferences.descriptions, s.preferences.stops];
                            format!(
                                "Account {} · {} local time on this device. Routesmith checks all active routes, including private rides, even when the app is closed. Automatic edits are saved without review.\n\n{}\n{}",
                                s.account, s.preferences.time,
                                daily_policy(fields, service.deletion_enabled()),
                                crate::controller::disclosure(s, fields, false, 0)
                            )
                        } else {
                            "Stop scheduled updates on this device. Your saved time and deletion permission stay unchanged.".into()
                        };
                        v.prompt(Prompt { title: label, action: label, danger: false }, detail, [], w, cx, move |v, [], cx| {
                            v.controller.update(cx, |c, cx| c.write(cx, move |d, s| d.schedule(s, enable)));
                            Ok(())
                        })
                    })),
            );
        }
        let mut detail = if schedule.state != "off" {
            schedule.message.clone()
        } else if !s.preferences.titles && !s.preferences.descriptions && !s.preferences.stops {
            "Off · Checks all active routes without changing titles, descriptions or stops."
                .to_owned()
        } else {
            "Off · Applies saved edits to all active routes without review.".to_owned()
        };
        if checking {
            detail = "Checking daily sync on this device…".into();
        } else if service.error.is_some() {
            detail = "Check daily sync status before continuing.".into();
        } else if let Some(next) = &schedule.next {
            detail.push_str(&format!(" · Next {next}"));
        }
        if let Some(last) = &schedule.latest {
            detail.push_str(&format!(" · Last {last}"));
        }
        div()
            .child(details)
            .child(super::controls::compact_row("Daily sync", detail, controls))
    }
}

#[test]
fn category_combinations_are_independent_of_permanent_deletion() {
    for mask in 0..8 {
        let fields = [mask & 1 != 0, mask & 2 != 0, mask & 4 != 0];
        for deletion in [false, true] {
            let text = daily_policy(fields, deletion);
            for (name, on) in ["Titles", "Descriptions", "Stops"].into_iter().zip(fields) {
                assert!(
                    text.contains(&format!("{name}: {}", if on { "automatic" } else { "off" }))
                );
            }
            assert_eq!(text.contains("permanently deleted"), deletion);
            assert_eq!(text.contains("deletion is off"), !deletion);
        }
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
