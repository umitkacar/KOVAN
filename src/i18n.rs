//! One message catalog for the user-visible text, in English and Turkish (#175).
//! A call site names a key and never branches on the language.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Lang {
    #[default]
    En,
    Tr,
}

impl Lang {
    /// `KOVAN_LANGUAGE=tr|en` decides. Otherwise the first non-empty of `LC_ALL`,
    /// `LC_MESSAGES` and `LANG` selects Turkish when it names the `tr` locale.
    pub(crate) fn from_env() -> Self {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let (all, messages, lang) = (var("LC_ALL"), var("LC_MESSAGES"), var("LANG"));
        Self::select(
            &var("KOVAN_LANGUAGE"),
            [all.as_str(), messages.as_str(), lang.as_str()],
        )
    }

    fn select(choice: &str, locale: [&str; 3]) -> Self {
        match choice {
            "tr" => return Lang::Tr,
            "en" => return Lang::En,
            _ => {}
        }
        let first = locale.into_iter().find(|value| !value.is_empty());
        // `tr`, `tr_TR.UTF-8` and `tr-TR`, but not another language such as `trv_TW`.
        match first.and_then(|value| value.strip_prefix("tr")) {
            Some(rest) if !rest.starts_with(|c: char| c.is_ascii_alphabetic()) => Lang::Tr,
            _ => Lang::En,
        }
    }
}

macro_rules! catalog {
    ($($key:ident => $en:literal, $tr:literal;)+) => {
        /// A catalog key. Every key carries both languages.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Msg {
            $($key,)+
        }

        impl Msg {
            #[cfg(test)]
            pub(crate) const ALL: &'static [Msg] = &[$(Msg::$key,)+];

            pub(crate) fn text(self, lang: Lang) -> &'static str {
                let (en, tr) = match self {
                    $(Msg::$key => ($en, $tr),)+
                };
                match lang {
                    Lang::En => en,
                    Lang::Tr => tr,
                }
            }
        }
    };
}

catalog! {
    // Status words: 10 cells from 29 columns up.
    Working => "WORKING", "ÇALIŞIYOR";
    Idle => "IDLE", "BOŞTA";
    Background => "BACKGROUND", "ARKA PLAN";
    Blocked => "BLOCKED", "BEKLİYOR";
    Waiting => "WAITING", "BEKLEMEDE";
    Done => "DONE", "BİTTİ";
    // #11: a session that missed the scan budget shows its last good read.
    Stale => "STALE", "ESKİ";
    Down => "DOWN", "KAPALI";
    Error => "ERROR", "HATA";
    Unread => "UNREAD", "OKUNMADI";
    Unknown => "UNKNOWN", "BELİRSİZ";
    Offline => "OFFLINE", "ÇEVRİMDIŞI";
    Shell => "SHELL", "TERM";
    Following => "FOLLOWING", "İZLİYOR";
    Partial => "PARTIAL", "KISMİ";
    Approval => "APPROVAL", "ONAY";
    // Status words for the 7-cell column below 29 columns.
    WorkingShort => "WORKING", "AKTİF";
    BackgroundShort => "BG", "ARKA";
    BlockedShort => "BLOCKED", "ENGEL";
    WaitingShort => "WAIT", "BEKLE";
    UnreadShort => "UNREAD", "YENİ";
    UnknownShort => "UNKNOWN", "MEÇHUL";
    OfflineShort => "OFFLINE", "KOPUK";
    // Machine rows and sections.
    Unassigned => "UNASSIGNED", "ATANMAMIŞ";
    External => "External", "Harici";
    Host => "Host", "Ana";
    ReadOnly => " RO", " SO";
    MachineOff => "OFF", "YOK";
    // Header, groups and badges.
    Panes => "panes", "panel";
    LocalGroup => "Local", "Yerel";
    Job => "JOB", "İŞ";
    Jobs => "JOBS", "İŞ";
    // Bottom line.
    NavFull => " Enter Open F9 Menu F10 Type / Find q Quit",
        " Enter Aç F9 Menü F10 Yaz / Ara q Çık";
    NavKeys => " Enter Open F9/F10 / Find q Quit", " Enter Aç F9/F10 / Ara q Çık";
    NavFind => " ↵ Open / Find q Quit", " ↵ Aç / Ara q Çık";
    NavQuit => " ↵ Open q Quit", " ↵ Aç q Çık";
    NavOpen => " ↵ Open", " ↵ Aç";
    HintLocal => " ◇ Local · unregistered", " ◇ Yerel · kayıt dışı";
    HintComposer => " ? Composer unconfirmed", " ? Giriş doğrulanamadı";
    HintObserver => " Read only · F9 Menu · / Find", " Salt okunur · F9 Menü · / Ara";
    HintMonitor => " / Find   q Exit   Read only", " / Ara   q Çık   Salt okunur";
    EscClear => "  Esc clear", "  Esc sil";
    PickerNew => " New", " Yeni";
    PickerKeys => " ↵ Start  Esc Cancel", " ↵ Başlat  Esc İptal";
    // Roster summary and empty states.
    SumWorking => "working", "aktif";
    SumIdle => "idle", "boşta";
    SumHelp => "need help", "bekleyen";
    JobsLine => " JOB  Background tasks:", " İŞ  Arka plan görevleri:";
    Loading => " Loading terminals…", " Paneller yükleniyor…";
    Unavailable => " Unavailable", " Erişilemiyor";
    ExpandAll => " a Expand all machines", " a Tüm makineleri aç";
    NoTerminals => " No terminals", " Terminal yok";
    NoMatches => " No matches", " Eşleşme yok";
    // Errors.
    ReadError => "Read", "Okuma";
    OpenError => "Open", "Açma";
    NewError => "New", "Yeni";
    WorkspaceUnavailable => "Workspace unavailable", "Çalışma alanı kullanılamıyor";
    WorkerStopped => "Snapshot worker stopped", "Anlık görüntü işçisi durdu";
}

/// Status words by pane state: the 10-cell word, then the word for the 7-cell column.
pub(crate) const STATES: [(&str, Msg, Msg); 16] = [
    ("working", Msg::Working, Msg::WorkingShort),
    ("idle", Msg::Idle, Msg::Idle),
    ("background", Msg::Background, Msg::BackgroundShort),
    ("blocked", Msg::Blocked, Msg::BlockedShort),
    ("waiting", Msg::Waiting, Msg::WaitingShort),
    ("done", Msg::Done, Msg::Done),
    ("down", Msg::Down, Msg::Down),
    ("error", Msg::Error, Msg::Error),
    ("unread", Msg::Unread, Msg::UnreadShort),
    ("unknown", Msg::Unknown, Msg::UnknownShort),
    ("offline", Msg::Offline, Msg::OfflineShort),
    ("shell", Msg::Shell, Msg::Shell),
    ("following", Msg::Following, Msg::Following),
    ("partial", Msg::Partial, Msg::Partial),
    ("approval", Msg::Approval, Msg::Approval),
    ("stale", Msg::Stale, Msg::Stale),
];

/// The catalog key for a pane state. `None` for a state the catalog does not know.
pub(crate) fn state(state: &str, roomy: bool) -> Option<Msg> {
    let &(_, full, short) = STATES.iter().find(|entry| entry.0 == state)?;
    Some(if roomy { full } else { short })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_key_has_both_languages() {
        for &key in Msg::ALL {
            for lang in [Lang::En, Lang::Tr] {
                assert!(!key.text(lang).trim().is_empty(), "{key:?} {lang:?}");
            }
        }
    }

    #[test]
    fn fixed_columns_hold_every_word_and_english_is_unchanged() {
        for (state, full, short) in STATES {
            let narrow = match state {
                "background" => "BG".to_owned(),
                "waiting" => "WAIT".to_owned(),
                _ => state.to_uppercase(),
            };
            assert_eq!(full.text(Lang::En), state.to_uppercase());
            assert_eq!(short.text(Lang::En), narrow);
            assert!(full.text(Lang::Tr).chars().count() <= 10, "{state}");
            assert!(short.text(Lang::Tr).chars().count() <= 7, "{state}");
        }
        for lang in [Lang::En, Lang::Tr] {
            assert!(Msg::External.text(lang).chars().count() <= 8);
            assert!(Msg::Host.text(lang).chars().count() <= 8);
            assert_eq!(Msg::ReadOnly.text(lang).chars().count(), 3);
            assert_eq!(Msg::MachineOff.text(lang).chars().count(), 3);
        }
    }

    #[test]
    fn the_switch_decides_then_the_locale() {
        let pick = Lang::select;
        assert_eq!(pick("tr", ["", "", "en_US.UTF-8"]), Lang::Tr);
        assert_eq!(pick("en", ["tr_TR.UTF-8", "", ""]), Lang::En);
        assert_eq!(pick("", ["", "", "tr_TR.UTF-8"]), Lang::Tr);
        assert_eq!(pick("", ["", "tr_TR", "en_US.UTF-8"]), Lang::Tr);
        assert_eq!(pick("", ["C", "", "tr_TR.UTF-8"]), Lang::En);
        assert_eq!(pick("", ["", "", "tr"]), Lang::Tr);
        assert_eq!(pick("", ["", "", "trv_TW"]), Lang::En);
        assert_eq!(pick("de", ["", "", "tr_TR.UTF-8"]), Lang::Tr);
        assert_eq!(pick("", ["", "", ""]), Lang::En);
    }
}
