//! Settings menu (sidebar, above the account): theme choice + window
//! decorations (title bar) toggle. Opens upward like the account dropdown.

use leptos::prelude::*;
use lucide_leptos::{Check, Settings as SettingsIcon};

use crate::stores::{use_stores, LOGOS, THEMES};

#[component]
pub fn Settings() -> impl IntoView {
    let settings = use_stores().settings;
    let open = RwSignal::new(false);

    Effect::new(move |_| {
        settings.init();
    });

    view! {
        <div class="dropdown">
            <button
                class="btn btn--sm btn--ghost gap-2"
                aria-label="Settings"
                aria-haspopup="true"
                aria-expanded=move || open.get().to_string()
                on:click=move |_| open.update(|o| *o = !*o)
            >
                <SettingsIcon attr:width="18" attr:height="18" />
                <span class="truncate">"Settings"</span>
            </button>

            <Show when=move || open.get()>
                // Invisible full-screen backdrop: click outside to close.
                <div class="dropdown__backdrop" on:click=move |_| open.set(false)></div>
                <div class="dropdown__menu">
                    <p class="section-label" style="margin-top:0">"Theme"</p>
                    <ul>
                        <For
                            each=move || { THEMES.to_vec() }
                            key=move |(id, _)| id.to_string()
                            children=move |(id, label)| {
                                let id_s = id.to_string();
                                let selected = move || settings.theme.get() == id;
                                view! {
                                    <li class="row">
                                        <button
                                            class="row__click"
                                            on:click=move |_| settings.set_theme(id_s.clone())
                                        >
                                            <span class="row__main truncate text-sm">{label}</span>
                                            {move || {
                                                selected()
                                                    .then(|| {
                                                        view! { <Check attr:width="16" attr:height="16" /> }
                                                    })
                                            }}
                                        </button>
                                    </li>
                                }
                            }
                        />
                    </ul>

                    <p class="section-label">"Logo"</p>
                    <ul>
                        <For
                            each=move || { LOGOS.to_vec() }
                            key=move |(id, _, _)| id.to_string()
                            children=move |(id, label, _)| {
                                let id_s = id.to_string();
                                let selected = move || settings.logo.get() == id;
                                view! {
                                    <li class="row">
                                        <button
                                            class="row__click"
                                            on:click=move |_| settings.set_logo(id_s.clone())
                                        >
                                            <span class="row__main truncate text-sm">{label}</span>
                                            {move || {
                                                selected()
                                                    .then(|| {
                                                        view! { <Check attr:width="16" attr:height="16" /> }
                                                    })
                                            }}
                                        </button>
                                    </li>
                                }
                            }
                        />
                    </ul>

                    <p class="section-label">"Preferences"</p>
                    <label class="toggle-row" style="padding:0.35rem 0.65rem">
                        <input
                            type="checkbox"
                            class="toggle"
                            prop:checked=move || !settings.decorations.get()
                            on:change=move |ev| {
                                // Checked = "hide title bar" → decorations off.
                                settings.set_decorations(!event_target_checked(&ev));
                            }
                        />
                        <span>"Hide title bar"</span>
                    </label>
                </div>
            </Show>
        </div>
    }
}
