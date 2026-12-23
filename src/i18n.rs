//! One message catalog for the user-visible text, in English and Turkish (#175).
//! A call site names a key and never branches on the language.

/// Match both spellings of dotted capital I without stripping unrelated accents.
pub(crate) fn search_text(text: &str) -> String {
    text.to_lowercase().replace("i\u{307}", "i")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Lang {
    #[default]
    En,
    Tr,
}

impl Lang {
    /// Only these literal tokens may be interpolated into tmux commands.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Tr => "tr",
        }
    }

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
    // Full status words. The two Turkish words for an open question need 13 cells.
    Working => "WORKING", "ÇALIŞIYOR";
    Idle => "STANDBY", "BEKLEMEDE";
    Background => "BACKGROUND", "ARKA PLAN";
    Blocked => "NEEDS YOU", "SİZİ BEKLİYOR";
    Waiting => "WAITING", "ASKIDA";
    Done => "DONE", "BİTTİ";
    // #11: a session that missed the scan budget shows its last good read.
    Stale => "STALE", "ESKİ";
    Down => "DOWN", "KAPALI";
    Error => "ERROR", "HATA";
    Unread => "UNREAD", "OKUNMADI";
    Unknown => "UNKNOWN", "BELİRSİZ";
    Offline => "OFFLINE", "ÇEVRİMDIŞI";
    // On the way out of an own view, while a long paste is still coming in.
    PasteMayCome => "Type {} to leave: a paste may still be on its way.", "Çıkmak için {} yazın: bir yapıştırma hâlâ yolda olabilir.";
    StillSending => "Your terminal is still sending. KOVAN throws it away and ends when it is over.", "Terminaliniz hâlâ gönderiyor. KOVAN gelenleri atıyor ve bitince kapanacak.";
    // The last row of an own view that looks back. The number of lines goes in place of the braces.
    LookingBack => "{} lines back · Shift+Page Down: forward · any key: now", "{} satır geride · Shift+Page Down: ileri · başka bir tuş: şimdi";
    Shell => "SHELL", "TERM";
    Following => "FOLLOWING", "İZLİYOR";
    Partial => "PARTIAL", "KISMİ";
    Approval => "APPROVAL", "ONAY BEKLİYOR";
    // Status words for the 7-cell column below 29 columns.
    WorkingShort => "WORKING", "AKTİF";
    BackgroundShort => "BG", "ARKA";
    BlockedShort => "NEEDS", "SİZDE";
    ApprovalShort => "APPR", "ONAY";
    IdleShort => "STANDBY", "BEKLEME";
    BlockedTiny => "YOU", "SİZ";
    ApprovalTiny => "APP", "ONY";
    IdleTiny => "STB", "BKL";
    WaitingShort => "WAIT", "ASKIDA";
    WaitingTiny => "WAI", "ASK";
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
    HintFeed => " ? Feed unavailable", " ? Veri akışı yok";
    HintComposer => " ? Composer unconfirmed", " ? Giriş doğrulanamadı";
    HintObserver => " Read only · F9 Menu · / Find", " Salt okunur · F9 Menü · / Ara";
    HintMonitor => " / Find   q Exit   Read only", " / Ara   q Çık   Salt okunur";
    EscClear => "  Esc clear", "  Esc sil";
    PickerNew => " New", " Yeni";
    PickerKeys => " ↵ Start  Esc Cancel", " ↵ Başlat  Esc İptal";
    // Roster summary and empty states.
    InboxWorking => "working", "ÇALIŞIYOR";
    InboxUnknown => "unknown", "BELİRSİZ";
    ActivePane => "active pane", "etkin panel";
    SumWorking => "working", "aktif";
    SumIdle => "standby", "beklemede";
    SumHelp => "need help", "bekleyen";
    JobsLine => " JOB  Background tasks:", " İŞ  Arka plan görevleri:";
    Loading => " Loading terminals…", " Paneller yükleniyor…";
    Unavailable => " Unavailable", " Erişilemiyor";
    ExpandAll => " a Expand all machines", " a Tüm makineleri aç";
    NoTerminals => " No terminals", " Terminal yok";
    NoMatches => " No matches", " Eşleşme yok";
    // The local sidebar. Keep the shortcut column separate from the actions.
    Windows => " windows", " pencereler";
    WindowsShort => " windows", " pencere";
    Agents => " agents", " ajanlar";
    Attention => " needs you", " sizi bekliyor";
    Pick => "▌pick  ", "▌seçim ";
    Focus => "▸focus", "▸odak";
    CaughtUp => " All caught up", " Bekleyen yok";
    EmptyList => " No panes", " Panel yok";
    SidebarFind => " Enter focus   Esc clear", " Enter aç   Esc temizle";
    SidebarKeys => " / Find   ? Keys", " / Ara   ? Tuşlar";
    SidebarFull => " ⬢ KOVAN   / Find  ? Keys", " ⬢ KOVAN  / Ara  ? Tuşlar";
    SidebarUnsaved => " Not saved   ? Keys", " Kaydedilmiyor  ? Tuşlar";
    SidebarZoom => " Zoom Ctrl+ Ctrl- Ctrl+0", " Boyut Ctrl+ Ctrl- Ctrl+0";
    KeysTitle => "KEYS   ? close", "TUŞLAR  ? kapat";
    SelectPane => "Select pane", "Panel seç";
    FocusPane => "Focus pane", "Panele geç";
    ChoosePane => "Choose a pane with Enter", "Enter ile panel seçin";
    Search => "Search", "Ara";
    ClearFilter => "Clear filter", "Filtreyi temizle";
    ShowWaiting => "Needs you", "Sizi bekleyenler";
    NextAlert => "Alert / unread", "Uyarı / yeni";
    PageMove => "Move by page", "Sayfa değiştir";
    FirstLast => "First / last", "İlk / son";
    RefreshNow => "Refresh now", "Şimdi yenile";
    Click => " Click", " Tıkla";
    Scroll => " Scroll", " Kaydır";
    Cursor => "Cursor", "İmleç";
    FocusedPane => "Active pane", "Etkin panel";
    PreviousPane => "Previous pane", "Önceki panel";
    ZoomReset => "Zoom / reset", "Boyut / sıfırla";
    QuitSidebar => "Quit sidebar", "Listeyi kapat";
    // The board's stored lane names and JSON values stay in English.
    TaskBoard => "TASK BOARD", "GÖREV PANOSU";
    TodoLane => "TODO", "YAPILACAK";
    DoingLane => "DOING", "YAPILIYOR";
    ReviewLane => "REVIEW", "İNCELEME";
    DoneLane => "DONE", "BİTTİ";
    TodoRail => "todo", "sırada";
    DoingRail => "doing", "süren";
    ReviewRail => "review", "incele";
    DoneRail => "done", "bitti";
    EmptyLane => "   Empty lane", "   Sütun boş";
    Empty => "   Empty", "   Boş";
    ChangeLanes => " Use h / l to change lanes", " h / l ile sütun değiştir";
    BoardFull => " hjkl / arrows  Move    1–4  Set lane    0  Auto    Enter  Focus    q  Quit",
        " hjkl / oklar  Gezin   1–4  Sütuna taşı   0  Otomatik   Enter  Aç   q  Çık";
    BoardMedium => " hjkl Move  1–4 Set  0 Auto  Enter Focus  q Quit",
        " hjkl Gezin  1–4 Taşı  0 Oto  Enter Aç  q Çık";
    BoardShort => " hjkl  1–4 Set  0 Auto  ↵  q", " hjkl  1–4 Taşı  0 Oto  ↵  q";
    FocusError => "Focus", "Odak";
    MoveError => "Move", "Taşıma";
    // Errors.
    ReadError => "Read", "Okuma";
    OpenError => "Open", "Açma";
    NewError => "New", "Yeni";
    WorkspaceUnavailable => "Workspace unavailable", "Çalışma alanı kullanılamıyor";
    WorkerStopped => "Snapshot worker stopped", "Anlık görüntü işçisi durdu";
    // Machine desk placeholders and offline reasons.
    Connecting => "Connecting…", "Bağlanıyor…";
    NoConnection => "No connection", "Bağlantı yok";
    LastSeen => "last seen", "son görülme";
    NoPanes => "No panes", "Panel yok";
    SshRefused => "ssh refused", "ssh reddetti";
    ViaRoute => "via", "üzerinden";
    Timeout => "timeout", "zaman aşımı";
    VersionMismatch => "version mismatch", "sürüm uyuşmuyor";
    ProgramMissing => "program missing", "program yok";
    EndpointError => "endpoint error", "uç nokta hatası";
    // The machine desk's right pane before a terminal is chosen (\r\n: raw terminal).
    Welcome => "  KOVAN   /   Machines\r\n\r\n  Choose a terminal on the left.\r\n\r\n  1–9    Jump to a machine\r\n  ▾ / ▸  Fold or expand a machine\r\n  c      Fold selected machine\r\n  C / a  Fold all / expand all\r\n  /      Find a terminal\r\n  Enter  Open selection\r\n  F9     Machine list\r\n  F10    Terminal\r\n  q      Close from the list\r\n\r\n  Host       Local\r\n  External   SSH\r\n  RO         Monitor only\r\n\r\n  Zoom from the list\r\n  f   Fit remote view (GNOME)\r\n  −   Smaller    +   Larger\r\n  =   Reset",
        "  KOVAN   /   Makineler\r\n\r\n  Soldan bir terminal seç.\r\n\r\n  1–9    Makineye atla\r\n  ▾ / ▸  Makineyi daralt veya aç\r\n  c      Seçili makineyi daralt\r\n  C / a  Hepsini daralt / hepsini aç\r\n  /      Terminal ara\r\n  Enter  Seçileni aç\r\n  F9     Makine listesi\r\n  F10    Terminal\r\n  q      Listeden kapat\r\n\r\n  Host       Yerel\r\n  External   SSH\r\n  RO         Yalnız izleme\r\n\r\n  Listeden yakınlaştır\r\n  f   Uzak görünümü sığdır (GNOME)\r\n  −   Küçült    +   Büyüt\r\n  =   Sıfırla";
}

/// Status words by pane state: full and compact.
pub(crate) const STATES: [(&str, Msg, Msg); 16] = [
    ("working", Msg::Working, Msg::WorkingShort),
    ("idle", Msg::Idle, Msg::IdleShort),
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
    ("approval", Msg::Approval, Msg::ApprovalShort),
    ("stale", Msg::Stale, Msg::Stale),
];

/// Whether the rule that found an open question knows it as a permission. Every other rule also
/// matches a choice or a form, and a window title says only that somebody has to act.
pub(crate) fn is_permission(state: &str, detail: &str) -> bool {
    state == "blocked"
        && matches!(
            detail,
            "bash_permission_prompt" | "generic_permission_prompt"
        )
}

/// The name under which a state is shown: a permission has its own word.
pub(crate) fn shown(state: &str, permission: bool) -> &str {
    if state == "blocked" && permission {
        "approval"
    } else {
        state
    }
}

/// Presentation only. Callers keep the original state for filtering and JSON.
pub(crate) fn pane_label(state: &str, lang: Lang, cells: usize) -> Option<&'static str> {
    let words = match state {
        "blocked" => [Msg::Blocked, Msg::BlockedShort, Msg::BlockedTiny],
        "approval" => [Msg::Approval, Msg::ApprovalShort, Msg::ApprovalTiny],
        "idle" => [Msg::Idle, Msg::IdleShort, Msg::IdleTiny],
        "waiting" if lang == Lang::Tr => [Msg::Waiting, Msg::WaitingShort, Msg::WaitingTiny],
        _ => return None,
    };
    words
        .into_iter()
        .map(|word| word.text(lang))
        .find(|word| word.chars().count() <= cells)
}

/// The catalog key for a pane state. `None` for a state the catalog does not know.
pub(crate) fn state(state: &str, roomy: bool) -> Option<Msg> {
    let &(_, full, short) = STATES.iter().find(|entry| entry.0 == state)?;
    Some(if roomy { full } else { short })
}

// Preserve the 16 ASCII cells and the three click targets on all terminals.
pub(crate) fn zoom_buttons(lang: Lang) -> &'static str {
    match lang {
        Lang::En => crate::zoom::BUTTONS,
        Lang::Tr => " [-] 100%   [+] ",
    }
}

/// The board and sidebar have different legacy English labels. Preserve those
/// fallbacks while fitting the Turkish state into the available column.
pub(crate) fn panel_label(code: &str, lang: Lang, cells: usize) -> Option<&'static str> {
    pane_label(code, lang, cells).or_else(|| {
        if lang != Lang::Tr {
            return None;
        }
        let full = state(code, true)?.text(lang);
        Some(if full.chars().count() <= cells {
            full
        } else {
            state(code, false)?.text(lang)
        })
    })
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
    fn display_names_leave_state_codes_unchanged() {
        for (code, en, tr, compact_en, compact_tr) in [
            ("blocked", "NEEDS YOU", "SİZİ BEKLİYOR", "NEEDS", "SİZDE"),
            ("approval", "APPROVAL", "ONAY BEKLİYOR", "APPR", "ONAY"),
            ("idle", "STANDBY", "BEKLEMEDE", "STANDBY", "BEKLEME"),
        ] {
            let full = state(code, true).unwrap();
            let short = state(code, false).unwrap();
            assert_eq!(full.text(Lang::En), en);
            assert_eq!(full.text(Lang::Tr), tr);
            assert_eq!(short.text(Lang::En), compact_en);
            assert_eq!(short.text(Lang::Tr), compact_tr);
        }
        assert!(state("standby", true).is_none());
    }

    #[test]
    fn only_a_known_permission_is_called_an_approval() {
        for (state, detail, word) in [
            ("blocked", "bash_permission_prompt", "APPROVAL"),
            ("blocked", "generic_permission_prompt", "APPROVAL"),
            // A question with choices, a plan or an edit, the title of Codex, a pane report.
            ("blocked", "live_blocked_form", "NEEDS YOU"),
            ("blocked", "legacy_no_prompt_blocker", "NEEDS YOU"),
            ("blocked", "osc_title_blocked", "NEEDS YOU"),
            ("blocked", "pane_report", "NEEDS YOU"),
            ("blocked", "", "NEEDS YOU"),
            ("idle", "bash_permission_prompt", "STANDBY"),
        ] {
            let name = shown(state, is_permission(state, detail));
            assert_eq!(
                pane_label(name, Lang::En, 13),
                Some(word),
                "{state} {detail}"
            );
        }
    }

    #[test]
    fn fixed_columns_hold_every_word() {
        for (state, full, short) in STATES {
            let narrow = match state {
                "background" => "BG".to_owned(),
                "blocked" => "NEEDS".to_owned(),
                "approval" => "APPR".to_owned(),
                "idle" => "STANDBY".to_owned(),
                "waiting" => "WAIT".to_owned(),
                _ => state.to_uppercase(),
            };
            let expected = match state {
                "blocked" => "NEEDS YOU".to_owned(),
                "idle" => "STANDBY".to_owned(),
                _ => state.to_uppercase(),
            };
            assert_eq!(full.text(Lang::En), expected);
            assert_eq!(short.text(Lang::En), narrow);
            let limit = if matches!(state, "blocked" | "approval") {
                13
            } else {
                10
            };
            assert!(full.text(Lang::Tr).chars().count() <= limit, "{state}");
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

    #[test]
    fn the_machine_welcome_has_the_same_keys_in_both_languages() {
        // #175: the welcome screen was English only after 12-18; Turkish must list the same keys.
        let en: Vec<&str> = Msg::Welcome.text(Lang::En).split("\r\n").collect();
        let tr: Vec<&str> = Msg::Welcome.text(Lang::Tr).split("\r\n").collect();
        assert_eq!(en.len(), tr.len());
        let key = |line: &str| line.split_whitespace().next().map(str::to_owned);
        for (e, t) in en.iter().zip(&tr) {
            assert_eq!(e.is_empty(), t.is_empty(), "{e:?} / {t:?}");
            if [
                "1–9", "c", "C", "/", "Enter", "F9", "F10", "q", "f", "−", "=",
            ]
            .iter()
            .any(|k| key(e).as_deref() == Some(k))
            {
                assert_eq!(key(e), key(t), "{e:?} / {t:?}");
            }
        }
        assert!(en[0].contains("Machines") && tr[0].contains("Makineler"));
        assert!(tr.iter().any(|l| l.contains("Yalnız izleme")));
    }
}
