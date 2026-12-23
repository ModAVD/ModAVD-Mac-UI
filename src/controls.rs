use crate::{model::Phase, state::desk};
use dioxus::prelude::*;

#[component]
pub fn Icon(name: &'static str) -> Element {
    let path = match name {
        "gear" => {
            "M9 3l.6-1h4.8l.7 3 2.3 1.4 2.9-.8 2.2 4-2.1 2v2.2l2.1 2-2.3 4-2.8-.9-2.3 1.3-.7 2h-4.8l-.7-2-2.3-1.3-2.8.9-2.3-4 2.1-2v-2.2l-2.1-2 2.2-4 2.9.8L8.9 5Z M15.5 12.3a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0"
        }
        "plus" => "M12 4v16M4 12h16",
        "landscape" => {
            "M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2Zm5 11h6"
        }
        "portrait" => {
            "M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Zm3 17h4"
        }
        "memory" => "M2 6h20v10H2zM5 10v2m4-2v2m4-2v2m4-2v2M5 16v3m4-3v3m6-3v3m4-3v3",
        "disk" => "M3 14l2.8-9h12.4l2.8 9M3 14h18v6H3zM6.5 17h.5m3 0h.5",
        "speed" => "M3.8 18a9.5 9.5 0 1 1 16.4 0ZM12 14l4-5m-4 5v.1",
        "density" => "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
        "refresh" => {
            "M20.5 10A8.5 8.5 0 0 0 5 7L3 10m0-6v6h6M3.5 14A8.5 8.5 0 0 0 19 17l2-3m0 6v-6h-6"
        }
        "tune" => {
            "M3 7h4m4 0h10M3 17h10m4 0h4M11 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0Zm6 10a2 2 0 1 1-4 0 2 2 0 1 1 4 0Z"
        }
        "arrow-up" => "M5 19 19 5M6 5h13v13",
        "next" => "m9 5 7 7-7 7",
        "previous" => "m15 5-7 7 7 7",
        "more" => "M5 11h1v1H5zM11.5 11h1v1h-1zM18 11h1v1h-1z",
        "play" => "M6 3.5 20 12 6 20.5Z",
        "stop" => "M5 5H19V19H5Z",
        "power" => "M12 2v10m5-7a9 9 0 1 1-10 0",
        "close" => "M5 5l14 14M19 5 5 19",
        "check" => "m4 12 5 5L20 6",
        "alert" => "M12 3 1.5 21h21L12 3ZM12 10v4m0 3v.25",
        "folder" => "M2.5 5h7l2 2h10v13h-19ZM3 10h18",
        "demo" => "M4 4h16v12H4Zm4 16h8M12 16v4M10 8l4 2-4 2Z",
        "swap" => "m7 3-4 4 4 4M3 7h17M17 21l4-4-4-4m4 4H4",
        "list" => "M8 5h13M8 12h13M8 19h13M3 5h1M3 12h1M3 19h1",
        "search" => "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6",
        "copy" => "M8 8h12v13H8ZM16 8V3H3v13h5",
        "trash" => "M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7",
        "view" => "M2 4h20v14H2ZM8 21h8M12 18v3",
        "show" => "M2 12Q12 -3 22 12Q12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
        "hide" => "M3 3l18 18M9 5.6Q16 3 22 12l-3 3.5m-3 2Q8 21 2 12l3.5-4M10 10a3 3 0 0 0 4 4",
        "detach" => {
            "M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1ZM9.5 9.5l5 5m0-5-5 5"
        }
        "camera" => "M3 7h4l2-3h6l2 3h4v13H3ZM16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
        "install" => "M12 2v12m-5-5 5 5 5-5M3 14v6h18v-6",
        "info" => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM11 11h1v5m-1 0h3M12 8v.2",
        "down" => "m6 9 6 6 6-6",
        "edit" => "M5 14 16 3l5 5-11 11-7 2ZM14 5l5 5",
        "chip" => "M5 5H19V19H5ZM9 9h6v6H9ZM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3",
        _ => "M2 12h20m-8-8 8 8-8 8",
    };
    rsx! {
        svg {
            class: "icon",
            view_box: "0 0 24 24",
            "aria-hidden": "true",
            stroke: "currentColor",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            stroke_width: "1.8",
            fill: if matches!(name, "play" | "stop" | "more") { "currentColor" } else { "none" },
            path { d: path }
        }
    }
}

#[component]
pub fn DeviceIcon(portrait: bool) -> Element {
    let name = if portrait { "portrait" } else { "landscape" };
    rsx! {
        span { class: "device-icon", aria_hidden: "true",
            Icon { name }
        }
    }
}

#[component]
pub fn Status(phase: Phase) -> Element {
    let t = desk().0.read().tr();
    rsx! {
        span { class: "status {phase.style()}",
            i { class: "dot {phase.style()}" }
            {phase.title(t)}
        }
    }
}
