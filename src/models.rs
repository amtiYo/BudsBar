//! What headphones there are: what they look like, how long they last and how to ask them for the charge.
//!
//! The table is for the picture and the first forecast. An unknown model works too:
//! its charge comes from Windows, and the program learns the time in a couple of hours.

use windows::core::GUID;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// An earbud without a stem, like Galaxy Buds2 Pro.
    Bean,
    /// With a stem, like AirPods.
    Stem,
    /// Over-ear and on-ear.
    OverEar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseShape {
    /// A square Samsung box seen from above.
    Square,
    /// An oblong case seen from the front.
    Pocket,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Samsung's own channel: every percent and the place of each earbud.
    Samsung { service: GUID, legacy: bool },
    /// AirPods and some Beats broadcast their charge in steps of 10%.
    Apple,
    /// The open Google Fast Pair channel, and if there is none, the charge that Windows sees.
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Model {
    pub form: Form,
    pub case: CaseShape,
    /// Battery life from the specs with noise cancelling. After that the forecast learns from the real drain.
    pub hours: f32,
    pub channel: Channel,
}

const SAMSUNG: GUID = GUID::from_u128(0x2e73a4ad_332d_41fc_90e2_16bef06523f2);
const SERIAL: GUID = GUID::from_u128(0x00001101_0000_1000_8000_00805f9b34fb);
const SAMSUNG_2019: GUID = GUID::from_u128(0x00001102_0000_1000_8000_00805f9b34fd);

const NEW: Channel = Channel::Samsung { service: SAMSUNG, legacy: false };
const OLD: Channel = Channel::Samsung { service: SERIAL, legacy: false };
const FIRST: Channel = Channel::Samsung { service: SAMSUNG_2019, legacy: true };

use Form::{Bean, OverEar, Stem};

/// Samsung: exact names before general ones. The channels differ between generations.
const GALAXY: &[(&str, Form, f32, Channel)] = &[
    ("buds4 pro", Stem, 6.0, NEW),
    ("buds4", Stem, 5.0, NEW),
    ("buds3 pro", Stem, 6.0, NEW),
    ("buds3 fe", Stem, 6.0, NEW),
    ("buds3", Stem, 5.0, NEW),
    ("buds2 pro", Bean, 5.0, NEW),
    ("buds2", Bean, 5.0, NEW),
    ("buds core", Bean, 5.0, NEW),
    ("buds fe", Bean, 6.0, NEW),
    ("buds pro", Bean, 5.0, OLD),
    ("buds live", Bean, 6.0, OLD),
    ("buds+", Bean, 11.0, OLD),
    ("buds", Bean, 6.0, FIRST),
];

/// Apple is recognized by the product id: everyone names their AirPods as they like.
const APPLE: &[(u16, &str, Form, f32)] = &[
    (0x2002, "airpods", Stem, 5.0),
    (0x200F, "airpods", Stem, 5.0),
    (0x2013, "airpods", Stem, 6.0),
    (0x2019, "airpods", Stem, 5.0),
    (0x201B, "airpods", Stem, 4.0),
    (0x2030, "airpods", Stem, 5.0),
    (0x2036, "airpods", Stem, 5.0),
    (0x200E, "airpods pro", Stem, 4.5),
    (0x2014, "airpods pro", Stem, 6.0),
    (0x2024, "airpods pro", Stem, 6.0),
    (0x2027, "airpods pro", Stem, 8.0),
    (0x200A, "airpods max", OverEar, 20.0),
    (0x201F, "airpods max", OverEar, 20.0),
    (0x202D, "airpods max", OverEar, 20.0),
    (0x2006, "beats solo3", OverEar, 40.0),
    (0x2012, "beats fit pro", Bean, 6.0),
];

/// The rest: a part of the name in lower case. The first match wins.
const OTHERS: &[(&str, Form, f32)] = &[
    // Sony
    ("wf-1000xm3", Bean, 6.0),
    ("wf-1000xm", Bean, 8.0),
    ("wf-c700", Bean, 7.5),
    ("wf-", Bean, 7.0),
    ("linkbuds", Bean, 6.0),
    ("wh-ch520", OverEar, 50.0),
    ("wh-ch720", OverEar, 35.0),
    ("wh-", OverEar, 30.0),
    ("ult wear", OverEar, 30.0),
    // Google, Nothing
    ("pixel buds", Bean, 7.0),
    ("cmf headphone", OverEar, 50.0),
    ("nothing headphone", OverEar, 35.0),
    ("nothing ear", Stem, 5.0),
    ("cmf buds", Stem, 6.0),
    // Beats on the regular channel
    ("beats studio buds", Bean, 5.0),
    ("beats solo buds", Bean, 18.0),
    ("powerbeats pro", Bean, 8.0),
    ("beats solo", OverEar, 40.0),
    ("beats studio", OverEar, 24.0),
    // JBL: they put TWS into the name
    ("jbl tune buds", Stem, 10.0),
    ("jbl tune beam", Stem, 10.0),
    ("jbl tune flex", Stem, 6.0),
    ("jbl wave", Stem, 8.0),
    ("jbl vibe", Stem, 8.0),
    ("jbl live flex", Stem, 6.0),
    ("jbl live beam", Stem, 7.0),
    ("jbl live buds", Bean, 7.0),
    ("jbl tour pro", Stem, 7.0),
    ("jbl tour one", OverEar, 35.0),
    ("jbl live", OverEar, 40.0),
    ("jbl tune", OverEar, 40.0),
    ("jbl quantum", OverEar, 30.0),
    // Bose
    ("bose qc earbuds", Bean, 6.0),
    ("bose qc ultra earbuds", Bean, 6.0),
    ("bose quietcomfort earbuds", Bean, 6.0),
    ("bose qc", OverEar, 24.0),
    ("bose quietcomfort", OverEar, 24.0),
    ("bose nc", OverEar, 20.0),
    // Sennheiser, Marshall, Jabra, Technics
    ("momentum true wireless", Bean, 7.0),
    ("mtw", Bean, 7.0),
    ("cx plus", Bean, 6.0),
    ("momentum 4", OverEar, 50.0),
    ("accentum true wireless", Bean, 6.0),
    ("accentum open", Stem, 6.0),
    ("accentum", OverEar, 45.0),
    ("motif", Bean, 6.0),
    ("minor", Stem, 7.0),
    ("major", OverEar, 80.0),
    ("monitor", OverEar, 60.0),
    ("jabra elite 45h", OverEar, 50.0),
    ("jabra elite 85h", OverEar, 36.0),
    ("jabra elite", Bean, 7.0),
    ("jabra evolve", OverEar, 30.0),
    ("eaz-", Bean, 7.0),
    ("eah-az100", Bean, 10.0),
    ("eah-az", Bean, 7.0),
    ("eah-a", OverEar, 45.0),
    // Soundcore
    ("soundcore life q", OverEar, 40.0),
    ("soundcore q", OverEar, 45.0),
    ("soundcore space q", OverEar, 45.0),
    ("soundcore space one", OverEar, 40.0),
    ("soundcore space a", Bean, 8.0),
    ("soundcore liberty", Stem, 8.0),
    ("soundcore", Stem, 7.0),
    // Skullcandy
    ("dime evo", Stem, 8.0),
    ("skullcandy dime", Stem, 3.5),
    ("indy evo", Stem, 6.0),
    ("skullcandy indy", Stem, 4.0),
    ("sesh evo", Bean, 5.0),
    ("crusher evo", OverEar, 40.0),
    // Chinese brands with stems
    ("redmi buds", Stem, 6.0),
    ("xiaomi buds", Stem, 6.0),
    ("mi true wireless", Stem, 5.0),
    ("freebuds studio", OverEar, 20.0),
    ("freebuds", Stem, 5.0),
    ("honor earbuds", Stem, 6.0),
    ("honor choice", Stem, 6.0),
    ("oneplus buds", Stem, 6.0),
    ("oppo enco", Stem, 6.0),
    ("realme buds", Stem, 6.0),
    ("moondrop", Stem, 6.0),
    ("earfun wave", OverEar, 40.0),
    ("earfun", Stem, 7.0),
    ("edifier w8", OverEar, 45.0),
    ("edifier", Stem, 6.0),
    ("qcy ht", Stem, 6.0),
    ("qcy h", OverEar, 45.0),
    ("qcy", Stem, 6.0),
    ("haylou s", OverEar, 45.0),
    ("haylou", Stem, 5.0),
    ("baseus bowie h", OverEar, 45.0),
    ("baseus", Stem, 6.0),
    ("tozo ht", OverEar, 45.0),
    ("tozo", Bean, 7.0),
    // Gaming ones with Bluetooth
    ("arctis gamebuds", Bean, 10.0),
    ("arctis", OverEar, 30.0),
    ("barracuda", OverEar, 40.0),
    ("hammerhead", Stem, 6.0),
    ("blackshark", OverEar, 50.0),
    ("cirro buds", Bean, 4.0),
    ("hyperx", OverEar, 60.0),
    ("cloud", OverEar, 60.0),
    ("g435", OverEar, 18.0),
    ("pro x 2", OverEar, 50.0),
    // Common words, for when the model is unknown
    ("earbuds", Bean, 6.0),
    ("buds", Stem, 6.0),
    ("tws", Stem, 6.0),
    ("earphones", Bean, 7.0),
    ("headphones", OverEar, 30.0),
    ("headset", OverEar, 25.0),
];

/// Bluetooth device class: headset, hands-free and headphones. Speakers and cars are not included.
fn worn_on_head(class: u32) -> bool {
    let (major, minor) = (class >> 8 & 0x1F, class >> 2 & 0x3F);
    major == 4 && matches!(minor, 1 | 2 | 6)
}

/// Returns `None` if these are not headphones. `apple` is set when Apple is the vendor.
pub fn recognize(name: &str, class: u32, apple: Option<u16>) -> Option<Model> {
    let name = name.to_lowercase();
    let pocket = |form, hours, channel| Model { form, case: CaseShape::Pocket, hours, channel };

    let known = APPLE.iter().find(|a| Some(a.0) == apple);
    // Without the id take the newest model with such a name.
    let known = known.or_else(|| APPLE.iter().filter(|a| name.contains(a.1)).max_by_key(|a| (a.1.len(), a.0)));
    if let Some(&(_, _, form, hours)) = known {
        return Some(pocket(form, hours, Channel::Apple));
    }
    // Phones are called "Galaxy" too, and half of the market is just "buds".
    if let Some((_, model)) = name.split_once("galaxy ")
        && let Some(&(_, form, hours, channel)) = GALAXY.iter().find(|g| model.starts_with(g.0))
    {
        return Some(Model { form, case: CaseShape::Square, hours, channel });
    }
    if let Some(&(_, form, hours)) = OTHERS.iter().find(|o| name.contains(o.0)) {
        // Nothing but the tail tells "JBL TUNE130NC TWS" from on-ear headphones.
        let form = if form == OverEar && name.contains("tws") { Stem } else { form };
        let hours = if form == Stem { hours.min(10.0) } else { hours };
        // A word like "cloud" can be in the name of anything, so the class matters too.
        if class == 0 || worn_on_head(class) {
            return Some(pocket(form, hours, Channel::Open));
        }
    }
    worn_on_head(class).then(|| pocket(OverEar, 20.0, Channel::Open))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADPHONES: u32 = 0x240418;
    const HEADSET: u32 = 0x240404;
    const SPEAKER: u32 = 0x240414;
    const PHONE: u32 = 0x5A020C;

    fn form(name: &str) -> Option<Form> {
        recognize(name, HEADSET, None).map(|m| m.form)
    }

    #[test]
    fn galaxy_models_use_their_own_channel() {
        let model = |name| recognize(name, HEADSET, None).unwrap();
        assert_eq!((model("Galaxy Buds2 Pro #3").form, model("Galaxy Buds2 Pro #3").channel), (Bean, NEW));
        assert_eq!((model("Galaxy Buds3 Pro (12AB)").form, model("Galaxy Buds FE").channel), (Stem, NEW));
        assert_eq!((model("Galaxy Buds Pro (0F1C)").channel, model("Galaxy Buds+ (1234)").channel), (OLD, OLD));
        assert_eq!(model("Galaxy Buds (59FE)").channel, FIRST);
    }

    #[test]
    fn airpods_are_known_by_number_not_by_name() {
        let model = recognize("Tom's headphones", HEADPHONES, Some(0x200A)).unwrap();
        assert_eq!((model.form, model.channel), (OverEar, Channel::Apple));
        assert_eq!(recognize("AirPods Pro — Office", HEADPHONES, None).unwrap().hours, 8.0);
        assert_eq!(recognize("AirPods Max", HEADPHONES, None).unwrap().form, OverEar);
    }

    #[test]
    fn popular_names() {
        for (name, expected) in [
            ("WH-1000XM5", OverEar),
            ("LE_WH-1000XM4", OverEar),
            ("WF-1000XM5", Bean),
            ("JBL TUNE760NC", OverEar),
            ("JBL TUNE130NC TWS", Stem),
            ("Bose QC Ultra Earbuds", Bean),
            ("Bose QuietComfort 45", OverEar),
            ("soundcore Life Q30", OverEar),
            ("Soundcore Liberty 4 NC", Stem),
            ("Redmi Buds 5 Pro", Stem),
            ("Nothing Ear (2)", Stem),
            ("Pixel Buds Pro", Bean),
            ("MAJOR IV", OverEar),
            ("EAH-AZ80", Bean),
            ("EAH-AZ100", Bean),
            ("EAH-A800", OverEar),
            ("ACCENTUM True Wireless", Bean),
            ("ACCENTUM Open", Stem),
            ("ACCENTUM Wireless", OverEar),
            ("HyperX Cirro Buds Pro", Bean),
            ("HyperX Cloud III Wireless", OverEar),
            ("Skullcandy Dime", Stem),
            ("Skullcandy Indy", Stem),
            ("Sesh Evo", Bean),
            ("Crusher Evo", OverEar),
            ("something unknown", OverEar),
        ] {
            assert_eq!(form(name), Some(expected), "{name}");
        }
    }

    #[test]
    fn ignores_everything_else() {
        assert_eq!(recognize("JBL Flip 6", SPEAKER, None), None);
        assert_eq!(recognize("Galaxy S25", PHONE, None), None);
        assert_eq!(recognize("Xbox Wireless Controller", 0x000508, None), None);
        assert_eq!(recognize("Cloud Speaker", SPEAKER, None), None);
    }
}
