//! Account picker dropdown: detected browser profiles, select / sign out.

use leptos::prelude::*;
use lucide_leptos::{CircleCheck, CircleUserRound, LogOut};

use super::restore_focus_on_close;
use crate::stores::use_stores;
use crate::types::BrowserAccount;

#[component]
pub fn AccountPicker() -> impl IntoView {
    let auth = use_stores().auth;

    Effect::new(move |_| {
        auth.init();
    });

    // Open state lives in the store so the global keyboard handler (`o` / Esc)
    // can drive the same dropdown.
    let open = auth.menu_open;
    let trigger = NodeRef::<leptos::html::Button>::new();
    restore_focus_on_close(open, trigger);

    let label = move || {
        auth.current
            .get()
            .map_or_else(|| "Sign in".to_string(), |a| a.display_name)
    };

    let is_selected = move |a: &BrowserAccount| {
        auth.current.with(|c| {
            c.as_ref()
                .is_some_and(|cur| cur.browser == a.browser && cur.profile == a.profile)
        })
    };

    view! {
        <div class="dropdown">
            <button
                node_ref=trigger
                class="btn btn--sm btn--ghost"
                aria-label="Account menu"
                aria-haspopup="true"
                aria-expanded=move || open.get().to_string()
                on:click=move |_| open.update(|o| *o = !*o)
            >
                <CircleUserRound attr:width="18" attr:height="18" />
                <span class="truncate" style="max-width:8rem">
                    {label}
                </span>
            </button>

            <Show when=move || open.get()>
                // Invisible full-screen backdrop: any click outside the menu
                // closes the dropdown.
                <div class="dropdown__backdrop" on:click=move |_| open.set(false)></div>
                <div class="dropdown__menu">
                    <div class="row-actions" style="margin-bottom:0.5rem">
                        <span class="font-semibold text-sm">"Account"</span>
                        <Show when=move || auth.is_authenticated()>
                            <button
                                class="btn btn--sm btn--ghost"
                                on:click=move |_| {
                                    auth.sign_out();
                                    open.set(false);
                                }
                            >
                                <LogOut attr:width="14" attr:height="14" />
                                "Sign out"
                            </button>
                        </Show>
                    </div>

                    {move || {
                        auth.error.get().map(|e| view! { <div class="alert alert--error text-xs">{e}</div> })
                    }}

                    {move || {
                        if auth.loading.get() {
                            view! {
                                <div class="empty">
                                    <span class="spinner"></span>
                                </div>
                            }
                                .into_any()
                        } else if auth.accounts.get().is_empty() {
                            view! {
                                <p class="muted text-xs">
                                    "No browser accounts detected. Sign in to YouTube in Chrome, Firefox, or Zen, then reopen Crusty."
                                </p>
                            }
                                .into_any()
                        } else {
                            view! {
                                <ul>
                                    <For
                                        each=move || auth.accounts.get()
                                        key=|a| format!("{}-{}", a.browser, a.profile)
                                        children=move |a| {
                                            let a_select = a.clone();
                                            let a_check = a.clone();
                                            let sub = format!("{} · {}", a.browser, a.profile);
                                            view! {
                                                <li class="row">
                                                    <button
                                                        class="row__click"
                                                        on:click=move |_| {
                                                            auth.select(a_select.clone());
                                                            open.set(false);
                                                        }
                                                    >
                                                        <div class="row__main">
                                                            <p class="row__title text-sm">
                                                                {a.display_name.clone()}
                                                            </p>
                                                            <p class="row__sub">{sub}</p>
                                                        </div>
                                                        {move || {
                                                            is_selected(&a_check)
                                                                .then(|| {
                                                                    view! {
                                                                        <CircleCheck attr:width="18" attr:height="18" />
                                                                    }
                                                                })
                                                        }}
                                                    </button>
                                                </li>
                                            }
                                        }
                                    />
                                </ul>
                            }
                                .into_any()
                        }
                    }}
                </div>
            </Show>
        </div>
    }
}
