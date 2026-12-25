use crate::util::UNKNOWN;

/// Windows 时区及其国家 首个为默认值 取自 Unicode CLDR windowsZones.xml
const ZONES: &[(&str, &str)] = &[
    ("AUS Central Standard Time", "AU"),
    ("AUS Eastern Standard Time", "AU"),
    ("Afghanistan Standard Time", "AF"),
    ("Alaskan Standard Time", "US"),
    ("Alberta Standard Time", "CA"),
    ("Aleutian Standard Time", "US"),
    ("Altai Standard Time", "RU"),
    ("Arab Standard Time", "SA BH KW QA YE"),
    ("Arabian Standard Time", "AE OM"),
    ("Arabic Standard Time", "IQ"),
    ("Argentina Standard Time", "AR"),
    ("Astrakhan Standard Time", "RU"),
    ("Atlantic Standard Time", "CA BM GL"),
    ("Aus Central W. Standard Time", "AU"),
    ("Azerbaijan Standard Time", "AZ"),
    ("Azores Standard Time", "PT GL"),
    ("Bahia Standard Time", "BR"),
    ("Bangladesh Standard Time", "BD BT"),
    ("Belarus Standard Time", "BY"),
    ("Bougainville Standard Time", "PG"),
    ("British Columbia Standard Time", "CA"),
    ("Canada Central Standard Time", "CA"),
    ("Cape Verde Standard Time", "CV"),
    ("Caucasus Standard Time", "AM"),
    ("Cen. Australia Standard Time", "AU"),
    ("Central America Standard Time", "GT BZ CR EC HN NI SV"),
    ("Central Asia Standard Time", "KG AQ CN IO"),
    ("Central Brazilian Standard Time", "BR"),
    ("Central Europe Standard Time", "HU AL CZ ME RS SI SK"),
    ("Central European Standard Time", "PL BA HR MK"),
    ("Central Pacific Standard Time", "SB AQ FM NC VU"),
    ("Central Standard Time", "US CA MX"),
    ("Central Standard Time (Mexico)", "MX"),
    ("Chatham Islands Standard Time", "NZ"),
    ("China Standard Time", "CN HK MO"),
    ("Cuba Standard Time", "CU"),
    (
        "E. Africa Standard Time",
        "KE AQ DJ ER ET KM MG SO TZ UG YT",
    ),
    ("E. Australia Standard Time", "AU"),
    ("E. Europe Standard Time", "MD"),
    ("E. South America Standard Time", "BR"),
    ("Easter Island Standard Time", "CL"),
    ("Eastern Standard Time", "US BS CA"),
    ("Eastern Standard Time (Mexico)", "MX"),
    ("Egypt Standard Time", "EG"),
    ("Ekaterinburg Standard Time", "RU"),
    ("FLE Standard Time", "UA AX BG EE FI LT LV"),
    ("Fiji Standard Time", "FJ"),
    ("GMT Standard Time", "GB ES FO GG IE IM JE PT"),
    ("GTB Standard Time", "RO CY GR"),
    ("Georgian Standard Time", "GE"),
    ("Greenland Standard Time", "GL"),
    (
        "Greenwich Standard Time",
        "IS BF CI GH GL GM GN GW LR ML MR SH SL SN TG",
    ),
    ("Haiti Standard Time", "HT"),
    ("Hawaiian Standard Time", "US CK PF"),
    ("India Standard Time", "IN"),
    ("Iran Standard Time", "IR"),
    ("Israel Standard Time", "IL"),
    ("Jordan Standard Time", "JO"),
    ("Kaliningrad Standard Time", "RU"),
    ("Korea Standard Time", "KR"),
    ("Libya Standard Time", "LY"),
    ("Line Islands Standard Time", "KI"),
    ("Lord Howe Standard Time", "AU"),
    ("Magadan Standard Time", "RU"),
    ("Magallanes Standard Time", "CL"),
    ("Manitoba Standard Time", "CA"),
    ("Marquesas Standard Time", "PF"),
    ("Mauritius Standard Time", "MU RE SC"),
    ("Middle East Standard Time", "LB"),
    ("Montevideo Standard Time", "UY"),
    ("Morocco Standard Time", "MA EH"),
    ("Mountain Standard Time", "US CA MX"),
    ("Mountain Standard Time (Mexico)", "MX"),
    ("Myanmar Standard Time", "MM CC"),
    ("N. Central Asia Standard Time", "RU"),
    ("Namibia Standard Time", "NA"),
    ("Nepal Standard Time", "NP"),
    ("New Zealand Standard Time", "NZ AQ"),
    ("Newfoundland Standard Time", "CA"),
    ("Norfolk Standard Time", "NF"),
    ("North Asia East Standard Time", "RU"),
    ("North Asia Standard Time", "RU"),
    ("North Korea Standard Time", "KP"),
    ("Omsk Standard Time", "RU"),
    ("Pacific SA Standard Time", "CL"),
    ("Pacific Standard Time", "US"),
    ("Pacific Standard Time (Mexico)", "MX"),
    ("Pakistan Standard Time", "PK"),
    ("Paraguay Standard Time", "PY"),
    ("Qyzylorda Standard Time", "KZ"),
    ("Romance Standard Time", "FR BE DK ES"),
    ("Russia Time Zone 10", "RU"),
    ("Russia Time Zone 11", "RU"),
    ("Russia Time Zone 3", "RU"),
    ("Russian Standard Time", "RU UA"),
    ("SA Eastern Standard Time", "GF AQ BR FK SR"),
    ("SA Pacific Standard Time", "CO BR CA EC JM KY PA PE"),
    (
        "SA Western Standard Time",
        "BO AG AI AW BB BL BQ BR CA CW DM DO GD GP GY KN LC MF MQ MS PR SX TT VC VG VI",
    ),
    ("SE Asia Standard Time", "TH AQ CX ID KH LA VN"),
    ("Saint Pierre Standard Time", "PM"),
    ("Sakhalin Standard Time", "RU"),
    ("Samoa Standard Time", "WS"),
    ("Sao Tome Standard Time", "ST"),
    ("Saratov Standard Time", "RU"),
    ("Singapore Standard Time", "SG BN ID MY PH"),
    (
        "South Africa Standard Time",
        "ZA BI BW CD LS MW MZ RW SZ ZM ZW",
    ),
    ("South Sudan Standard Time", "SS"),
    ("Sri Lanka Standard Time", "LK"),
    ("Sudan Standard Time", "SD"),
    ("Syria Standard Time", "SY"),
    ("Taipei Standard Time", "TW"),
    ("Tasmania Standard Time", "AU"),
    ("Tocantins Standard Time", "BR"),
    ("Tokyo Standard Time", "JP ID PW TL"),
    ("Tomsk Standard Time", "RU"),
    ("Tonga Standard Time", "TO"),
    ("Transbaikal Standard Time", "RU"),
    ("Turkey Standard Time", "TR"),
    ("Turks And Caicos Standard Time", "TC"),
    ("US Eastern Standard Time", "US"),
    ("US Mountain Standard Time", "US CA MX"),
    ("UTC-08", "PN"),
    ("UTC-09", "PF"),
    ("Ulaanbaatar Standard Time", "MN"),
    ("Venezuela Standard Time", "VE"),
    ("Vladivostok Standard Time", "RU"),
    ("Volgograd Standard Time", "RU"),
    ("W. Australia Standard Time", "AU"),
    (
        "W. Central Africa Standard Time",
        "NG AO BJ CD CF CG CM DZ GA GQ NE TD TN",
    ),
    (
        "W. Europe Standard Time",
        "DE AD AT CH GI IT LI LU MC MT NL NO SE SJ SM VA",
    ),
    ("W. Mongolia Standard Time", "MN"),
    ("West Asia Standard Time", "UZ AQ KZ MV TF TJ TM"),
    ("West Bank Standard Time", "PS"),
    ("West Pacific Standard Time", "PG AQ FM GU MP"),
    ("Yakutsk Standard Time", "RU"),
    ("Yukon Standard Time", "CA"),
];

/// 时区含多个国家时 由系统区域设置选出其中一个
pub fn country_of(locale: &str, tz: &str) -> String {
    let from_locale = locale_country(locale);
    let Some((_, countries)) = ZONES
        .iter()
        .find(|(name, _)| tz.trim().eq_ignore_ascii_case(name))
    else {
        return from_locale.unwrap_or_else(|| UNKNOWN.to_string());
    };
    let mut countries = countries.split(' ');
    let default = countries.next().unwrap_or(UNKNOWN);
    from_locale
        .filter(|code| code == default || countries.any(|c| c == code))
        .unwrap_or_else(|| default.to_string())
}

fn locale_country(locale: &str) -> Option<String> {
    locale
        .trim()
        .split(['-', '_'])
        .skip(1)
        .find(|part| {
            (part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
                || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()))
        })
        .map(str::to_ascii_uppercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_zone_outranks_the_locale() {
        assert_eq!(country_of("en-US", "China Standard Time"), "CN");
        assert_eq!(country_of("en-AS", "Bangladesh Standard Time"), "BD");
        assert_eq!(country_of("en-US", "Russian Standard Time"), "RU");
        assert_eq!(country_of("es-419", "Eastern Standard Time"), "US");
        assert_eq!(country_of("", "Tokyo Standard Time"), "JP");
    }

    #[test]
    fn the_locale_picks_among_countries_that_share_a_zone() {
        assert_eq!(country_of("it-IT", "W. Europe Standard Time"), "IT");
        assert_eq!(country_of("en-US", "W. Europe Standard Time"), "DE");
        assert_eq!(country_of("vi-VN", "SE Asia Standard Time"), "VN");
        assert_eq!(country_of("fr-CA", "Eastern Standard Time"), "CA");
        assert_eq!(country_of("zh-Hant-HK", "china standard time"), "HK");
    }

    #[test]
    fn the_locale_stands_alone_without_a_known_zone() {
        assert_eq!(country_of("zh-Hant-TW", ""), "TW");
        assert_eq!(country_of("ru_RU", "Mars Standard Time"), "RU");
        assert_eq!(country_of("es-419", ""), "419");
        assert_eq!(country_of("en", "Mars Standard Time"), UNKNOWN);
        assert_eq!(country_of("", ""), UNKNOWN);
    }

    #[test]
    fn zones_are_listed_once_with_country_codes() {
        for (i, (name, countries)) in ZONES.iter().enumerate() {
            assert!(!ZONES[..i].iter().any(|(n, _)| n == name), "{name}");
            assert!(countries.split(' ').all(|c| c.len() == 2), "{name}");
        }
    }
}
