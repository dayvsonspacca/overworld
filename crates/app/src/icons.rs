//! The app's icons: 24-unit grid, one 1.75-unit stroke. Shapes follow Lucide (ISC licence).

use rune::Icon;

macro_rules! icons {
    ($($name:ident = $body:literal;)*) => {$(
        pub static $name: Icon = Icon {
            name: concat!("ow-", stringify!($name)),
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };
    )*};
}

icons! {
    HOME = r#"<path d="M4 10.5 12 4l8 6.5V19a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 19Z"/><path d="M9.5 20.5V14h5v6.5"/>"#;
    PLUS = r#"<path d="M5 12h14M12 5v14"/>"#;
    SIDEBAR = r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M9.5 4.5v15"/>"#;
    FILES = r#"<path d="M3.5 6.5a2 2 0 0 1 2-2h3.6l2 2.5h7.4a2 2 0 0 1 2 2v8.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z"/>"#;
    FILE = r#"<path d="M14 3.5H7A1.5 1.5 0 0 0 5.500 5v14A1.500 1.500 0 0 0 7 20.500h10a1.500 1.500 0 0 0 1.500-1.500V8Z"/><path d="M14 3.500V8h4.500"/>"#;
    BRANCH = r#"<path d="M6.500 4v11"/><circle cx="17.500" cy="6.500" r="2.500"/><circle cx="6.500" cy="17.500" r="2.500"/><path d="M17.500 9a8.500 8.500 0 0 1-8.500 8.500"/>"#;
    REVIEW = r#"<rect x="4.500" y="3.500" width="15" height="17" rx="2"/><path d="M12 7v6M9 10h6M9 16.500h6"/>"#;
    CLOSE = r#"<path d="M18 6 6 18M6 6l12 12"/>"#;
    CHECK = r#"<path d="M20 6.500 9.500 17.500 4 12"/>"#;
    ARROW_UP = r#"<path d="M12 19.500v-15M5.500 11 12 4.500l6.500 6.500"/>"#;
    ARROW_DOWN = r#"<path d="M12 4.500v15M18.500 13 12 19.500 5.500 13"/>"#;
    ARROW_RIGHT = r#"<path d="M4.500 12h15M13 5.500l6.500 6.500-6.500 6.500"/>"#;
    CHEVRON_DOWN = r#"<path d="m6.500 9.500 5.500 5.500 5.500-5.500"/>"#;
    CHEVRON_RIGHT = r#"<path d="m9.500 6.500 5.500 5.500-5.500 5.500"/>"#;
    PAPERCLIP = r#"<path d="m20 11.500-7.800 7.800a4.950 4.950 0 0 1-7-7l8.200-8.200a3.300 3.300 0 0 1 4.700 4.700l-8.200 8.200a1.650 1.650 0 0 1-2.350-2.350l7.500-7.500"/>"#;
    AT = r#"<circle cx="12" cy="12" r="3.750"/><path d="M15.750 8.250V13a2.600 2.600 0 0 0 5.200 0v-1a9 9 0 1 0-3.500 7.100"/>"#;
    TERMINAL = r#"<path d="m5 17 5.500-5L5 7M12.500 18H19"/>"#;
    PENCIL = r#"<path d="M4 20l1.200-4.600L16.300 4.300a2.050 2.050 0 0 1 2.900 0l.5.500a2.050 2.050 0 0 1 0 2.900L8.600 18.800Z"/>"#;
    SEARCH = r#"<circle cx="11" cy="11" r="6.500"/><path d="m20 20-4.400-4.400"/>"#;
    GLOBE = r#"<circle cx="12" cy="12" r="8.500"/><path d="M3.500 12h17M12 3.500c2.300 2.400 3.500 5.300 3.500 8.500s-1.200 6.100-3.500 8.500c-2.300-2.400-3.500-5.300-3.500-8.500s1.200-6.100 3.500-8.500Z"/>"#;
    WRENCH = r#"<path d="M14.700 6.300a4.600 4.600 0 0 1 5.600-.8l-3 3 .6 1.600 1.600.6 3-3a4.600 4.600 0 0 1-6.300 5.500L9 20.400a2.250 2.250 0 0 1-3.200-3.200l7.200-7.200a4.600 4.600 0 0 1 1.700-3.700Z" transform="translate(-1.500 0)"/>"#;
    SHIELD = r#"<path d="M12 3.500 5 6v5.500c0 4.300 2.900 7.700 7 9 4.100-1.300 7-4.700 7-9V6Z"/><path d="m9.500 9.500 5 5M14.500 9.500l-5 5"/>"#;
    TRASH = r#"<path d="M4.500 6.500h15M9.500 6.500V4.500h5v2M6.500 6.500l.8 12.500a1.500 1.500 0 0 0 1.500 1.500h6.400a1.500 1.500 0 0 0 1.500-1.500l.8-12.500M10 11v5M14 11v5"/>"#;
    UPLOAD = r#"<path d="M12 15.500v-11M7 9l5-4.500L17 9M4.500 15.500V18A2.500 2.500 0 0 0 7 20.500h10a2.500 2.500 0 0 0 2.500-2.500v-2.500"/>"#;
    DOWNLOAD = r#"<path d="M12 4.500v11M7 11l5 4.500 5-4.500M4.500 15.500V18A2.500 2.500 0 0 0 7 20.500h10a2.500 2.500 0 0 0 2.500-2.500v-2.500"/>"#;
    COMMENT = r#"<path d="M20.500 12a7.500 7.500 0 0 1-11 6.600L4 20l1.400-4.700A7.500 7.500 0 1 1 20.500 12Z"/>"#;
    MORE = r#"<path d="M5.500 12h.010M12 12h.010M18.500 12h.010" stroke-width="2.600"/>"#;
    RETRY = r#"<path d="M4 12a8 8 0 1 0 2.500-5.800L4 8.500M4 4v4.500h4.500"/>"#;
    ALERT = r#"<circle cx="12" cy="12" r="8.500"/><path d="M12 7.500v5M12 16h.010"/>"#;
    CLOCK = r#"<circle cx="12" cy="12" r="8.500"/><path d="M12 7v5l3.500 2"/>"#;
    SUN = r#"<circle cx="12" cy="12" r="4"/><path d="M12 3v1.500M12 19.500V21M3 12h1.500M19.500 12H21M5.600 5.600l1.100 1.100M17.300 17.300l1.100 1.100M18.400 5.600l-1.100 1.100M6.700 17.300l-1.100 1.100"/>"#;
    MOON = r#"<path d="M20 13.800A8.250 8.250 0 1 1 10.200 4a6.500 6.500 0 0 0 9.800 9.800Z"/>"#;
    POWER = r#"<path d="M12 3.500V12M17.700 7a8 8 0 1 1-11.400 0"/>"#;
    EXTERNAL = r#"<path d="M14 4.500h5.500V10M19.500 4.500 11 13M17.500 13.500V18a1.500 1.500 0 0 1-1.500 1.500H6A1.500 1.500 0 0 1 4.500 18V8A1.500 1.500 0 0 1 6 6.500h4.500"/>"#;
    COPY = r#"<rect x="8.500" y="8.500" width="12" height="12" rx="2"/><path d="M5.500 15.500a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2"/>"#;
    UNIFIED = r#"<rect x="3.500" y="4.500" width="17" height="15" rx="2"/><path d="M7 9.500h10M7 14.500h10"/>"#;
    SPLIT = r#"<rect x="3.500" y="4.500" width="17" height="15" rx="2"/><path d="M12 4.500v15"/>"#;
    IMAGE = r#"<rect x="4" y="4" width="16" height="16" rx="2"/><circle cx="9" cy="9" r="1.500"/><path d="m20 15-3.600-3.600a1.500 1.500 0 0 0-2.100 0L5.700 20"/>"#;
}

/// Filled, unlike the others: the Stop button's square.
pub static STOP: Icon = Icon {
    name: "ow-STOP",
    view: 24.0,
    body: r#"<rect x="5" y="5" width="14" height="14" rx="2.500" fill="currentColor"/>"#,
};
