use deviceout_i18n::Script;
use nih_plug_egui::egui::{Context, FontData, FontDefinitions, FontFamily};

const SANS: (&str, &[u8]) = (
    "deviceout-sans",
    include_bytes!("../../assets/fonts/DeviceOutSans-Regular.ttf"),
);
const SANS_MEDIUM: (&str, &[u8]) = (
    "deviceout-sans-medium",
    include_bytes!("../../assets/fonts/DeviceOutSans-Medium.ttf"),
);
const NOTO: (&str, &[u8]) = (
    "noto-sans",
    include_bytes!("../../assets/fonts/NotoSans-Regular.ttf"),
);
const THAI: (&str, &[u8]) = (
    "noto-thai",
    include_bytes!("../../assets/fonts/NotoSansThai-Regular.ttf"),
);
const CJK: &[u8] = include_bytes!("../../assets/fonts/NotoSansCJK-Regular.ttc");
const JP: (&str, u32) = ("noto-cjk-jp", 0);
const KR: (&str, u32) = ("noto-cjk-kr", 1);
const SC: (&str, u32) = ("noto-cjk-sc", 2);
const TC: (&str, u32) = ("noto-cjk-tc", 3);

const MEDIUM: &str = "medium";

pub(super) fn family(medium: bool) -> FontFamily {
    if medium {
        FontFamily::Name(MEDIUM.into())
    } else {
        FontFamily::Proportional
    }
}

pub(super) fn install(ctx: &Context, script: Script) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [SANS, SANS_MEDIUM, NOTO, THAI] {
        let data = FontData::from_static(bytes);
        fonts.font_data.insert(name.into(), data.into());
    }
    for (name, index) in [JP, KR, SC, TC] {
        let mut data = FontData::from_static(CJK);
        data.index = index;
        fonts.font_data.insert(name.into(), data.into());
    }

    let mut fallbacks = fallbacks(script);
    fallbacks.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    for (medium, (name, _)) in [(false, SANS), (true, SANS_MEDIUM)] {
        let chain = std::iter::once(name.to_string())
            .chain(fallbacks.iter().cloned())
            .collect();
        fonts.families.insert(family(medium), chain);
    }
    ctx.set_fonts(fonts);
}

fn fallbacks(script: Script) -> Vec<String> {
    let own = match script {
        Script::Latin => NOTO.0,
        Script::Hans => SC.0,
        Script::Hant => TC.0,
        Script::Japanese => JP.0,
        Script::Korean => KR.0,
        Script::Thai => THAI.0,
    };
    let mut chain = vec![own.to_string()];
    for name in [NOTO.0, SC.0, JP.0, KR.0, THAI.0] {
        if name != own {
            chain.push(name.into());
        }
    }
    chain
}
