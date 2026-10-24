//! Settings menu (sidebar, above the account): theme choice + window
//! decorations (title bar) toggle. Opens upward like the account dropdown.

use leptos::prelude::*;
use leptos::task::spawn_local;
use lucide_leptos::{Check, RefreshCw, Settings as SettingsIcon};

use super::restore_focus_on_close;
use crate::stores::{use_stores, THEMES};
use crate::{tauri, theme};

#[component]
pub fn Settings() -> impl IntoView {
    let settings = use_stores().settings;
    // Open state lives in the store so the global Esc handler can close it.
    let open = settings.menu_open;
    let trigger = NodeRef::<leptos::html::Button>::new();
    restore_focus_on_close(open, trigger);

    Effect::new(move |_| {
        settings.init();
    });

    // Outcome of the last regenerate (which wallpaper the palette came from, or
    // why nothing applied). The backend asks the desktop shell (Noctalia) to
    // re-render its templates; where that isn't available we still re-read the
    // file matugen/whatever last wrote, so the button is never a no-op.
    let theme_status = RwSignal::new(None::<String>);
    let regenerate_theme = move |_| {
        spawn_local(async move {
            theme_status.set(Some("Regenerating…".into()));
            let regen = tauri::invoke_unit("regenerate_theme", &serde_json::json!({})).await;
            let status = theme::reload().await;
            theme_status.set(Some(match regen {
                Ok(()) => status,
                Err(e) => format!("{e}. {status}"),
            }));
        });
    };

    view! {
        <div class="dropdown">
            <button
                node_ref=trigger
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
                    <Show when=move || settings.theme.get() == "matugen">
                        <div class="row-actions">
                            <span class="muted text-xs">{move || theme_status.get()}</span>
                            <button class="btn btn--sm btn--ghost" on:click=regenerate_theme>
                                <RefreshCw attr:width="14" attr:height="14" />
                                "Regenerate theme"
                            </button>
                        </div>
                    </Show>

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
