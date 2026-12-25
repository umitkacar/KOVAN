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
    PaneOne => "pane", "panel";
    LocalGroup => "Local", "Yerel";
    Job => "JOB", "İŞ";
    Jobs => "JOBS", "İŞ";
    // Bottom line.
    NavFull => " Enter Open F9 Menu F10 Type / Find ? Keys q Quit",
        " Enter Aç F9 Menü F10 Yaz / Ara ? Tuşlar q Çık";
    NavKeys => " Enter Open F9/F10 ? Keys q Quit", " Enter Aç F9/F10 ? Tuşlar q Çık";
    NavFind => " ↵ Open / Find ? q Quit", " ↵ Aç / Ara ? q Çık";
    NavQuit => " ↵ Open q Quit", " ↵ Aç q Çık";
    NavOpen => " ↵ Open", " ↵ Aç";
    HintLocal => " ◇ Local · unregistered", " ◇ Yerel · kayıt dışı";
    HintFeed => " ? Feed unavailable", " ? Veri akışı yok";
    HintComposer => " ? Composer unconfirmed", " ? Giriş doğrulanamadı";
    HintObserver => " Read only · F9 Menu · / Find", " Salt okunur · F9 Menü · / Ara";
    HintMonitor => " / Find ? Keys q Exit Read only", " / Ara ? Tuşlar q Çık Salt okunur";
    HintNeeds => " Needs you   Esc All", " Sizi bekleyenler   Esc Hepsi";
    EscClear => "  Esc clear", "  Esc sil";
    PickerNew => " New", " Yeni";
    // The keys of the rail, behind `?`: a key and what it does, one pair in a line.
    RailHelp => "KEYS   ? closes\n↑↓ jk\tSelect\nEnter\tOpen, type there\nF9 F10\tList / terminal\n/\tSearch\nEsc\tClear, show all\nn\tNeeds you\nr\tRefresh now\n?\tThese keys\nq\tClose the desk",
        "TUŞLAR   ? kapatır\n↑↓ jk\tSeç\nEnter\tAç, orada yaz\nF9 F10\tListe / terminal\n/\tAra\nEsc\tTemizle, hepsi\nn\tSizi bekleyen\nr\tŞimdi yenile\n?\tBu tuşlar\nq\tMasayı kapat";
    RailHelpRead => "KEYS   ? closes\n↑↓ jk\tSelect\n/\tSearch\nEsc\tClear, show all\nn\tNeeds you\nr\tRefresh now\n?\tThese keys\nq\tClose the desk",
        "TUŞLAR   ? kapatır\n↑↓ jk\tSeç\n/\tAra\nEsc\tTemizle, hepsi\nn\tSizi bekleyen\nr\tŞimdi yenile\n?\tBu tuşlar\nq\tMasayı kapat";
    RailHelpAgent => "N\tNew agent beside it", "N\tYanına yeni ajan";
    RailHelpMachines => "1–9\tJump to a machine\nc C a\tFold / all / open", "1–9\tMakineye atla\nc C a\tKatla / hepsi / aç";
    // What was typed after `kovan` and is no command.
    NoCommand => "`{}` is no command of KOVAN", "`{}` bir KOVAN komutu değil";
    WrongWords => "`{}` is written like this:", "`{}` şöyle yazılır:";
    DidYouMean => "Did you mean `kovan {}`?", "`kovan {}` mı demek istediniz?";
    AllCommands => "All commands: kovan --help", "Bütün komutlar: kovan --help";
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
    SidebarClosed => "Sidebar closed. Run kovan open to bring it back", "Kenar çubuğu kapandı. Geri getirmek için: kovan open";
    // The board's stored lane names and JSON values stay in English.
    TaskBoard => "TASK BOARD", "GÖREV PANOSU";
    TodoLane => "TODO", "YAPILACAK";
    DoingLane => "DOING", "YAPILIYOR";
    ReviewLane => "REVIEW", "İNCELEME";
    // kovan review: the screen. The keys stand in columns, the last one comes from the way it was opened.
    ReviewStaged => "Staged", "Hazırlanmış değişiklikler";
    ReviewUnstaged => "Unstaged", "Hazırlanmamış değişiklikler";
    ReviewRaw => " · Warning: Git filters disabled, raw content may differ", " · Uyarı: Git süzgeçleri kapalı, ham içerik farklı olabilir";
    ReviewNothing => "No changes.", "Değişiklik yok.";
    ReviewNothingElse => "No changes in files that Git knows.", "Git'in tanıdığı dosyalarda değişiklik yok.";
    ReviewNew => "New files, not in Git yet: {}", "Git'e henüz eklenmemiş yeni dosyalar: {}";
    ReviewNewMore => "and {} more", "ve {} tane daha";
    ReviewNewUnknown => "New files could not be listed. git status names them.", "Yeni dosyalar listelenemedi. git status onları gösterir.";
    ReviewPulls => "Open pull requests · {} shown · {}", "Açık birleştirme istekleri · {} tanesi listede · {}";
    ReviewNoPulls => "No open pull requests.", "Açık birleştirme isteği yok.";
    ReviewHere => "current repository", "bu depo";
    ReviewNobody => "unknown", "bilinmiyor";
    PullDraft => "DRAFT", "TASLAK";
    PullOpen => "OPEN", "AÇIK";
    PullClosed => "CLOSED", "KAPALI";
    PullMerged => "MERGED", "BİRLEŞTİ";
    ReviewKeys => "j/k, arrows    scroll\nPgUp/PgDn      page\nh/l, ←/→       pan\nn/p            next/previous file\ng/G            first/last line\n?              toggle keys", "j/k, oklar     kaydır\nPgUp/PgDn      sayfa sayfa\nh/l, ←/→       yana kaydır\nn/p            sonraki/önceki dosya\ng/G            ilk/son satır\n?              tuşları göster ya da gizle";
    ReviewQuitKey => "q, Esc         quit", "q, Esc         çık";
    ReviewGoOnKey => "q, Esc         go on to the question; Ctrl-C stops", "q, Esc         soruya geç; Ctrl-C vazgeçer";
    ReviewBar => " j/k Scroll   h/l Pan   n/p File   ? Keys   q Quit", " j/k Kaydır   h/l Yana   n/p Dosya   ? Tuşlar   q Çık";
    ReviewBarGoOn => " j/k Scroll   h/l Pan   n/p File   ? Keys   q Go on", " j/k Kaydır   h/l Yana   n/p Dosya   ? Tuşlar   q Devam";
    // kovan review --open: all that the yes is for. The names of the rows fit 12 columns.
    OpenNotYet => "NOT OPEN YET", "HENÜZ AÇILMADI";
    OpenNew => "KOVAN · A new pull request. It is not open yet.", "KOVAN · Yeni bir birleştirme isteği (pull request). Henüz açılmadı.";
    OpenRepository => "Repository", "Depo";
    OpenPrivate => "private: only the people who were let in can read it", "özel: yalnız izin verilenler okuyabilir";
    OpenInternal => "internal: everybody in the organization can read it", "kurum içi: kurumdaki herkes okuyabilir";
    OpenPublic => "public: everybody can read it", "herkese açık: herkes okuyabilir";
    OpenInto => "Into", "Hedef";
    OpenCommit => "Commit", "Commit";
    OpenCommits => "Commits", "Commit'ler";
    OpenFiles => "Files", "Dosyalar";
    OpenMore => "and {} more", "ve {} tane daha";
    OpenTogether => "Together", "Toplam";
    OpenDraft => "Draft", "Taslak";
    OpenIsDraft => "yes", "evet";
    OpenNoDraft => "no", "hayır";
    OpenTitle => "Title", "Başlık";
    OpenText => "Text", "Metin";
    OpenNoText => "(none)", "(yok)";
    OpenSeen => "You have looked at lines 1 to {} of {}.", "İlk {} satıra baktınız; toplam {} satır var.";
    OpenUnseenOne => "{} file is in it whose lines you have not seen, because GitHub does not show them: {}", "Satırlarını görmediğiniz {} dosya var, çünkü GitHub onu göstermiyor: {}";
    OpenUnseen => "{} files are in it whose lines you have not seen, because GitHub does not show them: {}", "Satırlarını görmediğiniz {} dosya var, çünkü GitHub onları göstermiyor: {}";
    OpenLimit => "GitHub names {} files at most, so there may be more in it than you have seen.", "GitHub en çok {} dosya bildirir; içinde gördüğünüzden fazlası olabilir.";
    OpenQuestion => "Open this pull request? Type {} and press Enter: ", "Bu birleştirme isteği açılsın mı? {} yazıp Enter'a basın: ";
    // Between the words that are taken for a yes.
    OpenOr => " or ", " ya da ";
    OpenNothing => "nothing was opened", "hiçbir şey açılmadı";
    OpenDone => "Open: {}  {}", "Açıldı: {}  {}";
    OpenComments => "Comments for the agent that wrote it: kovan review --pr {} --comments --wait", "İsteği yazan ajana yorumları iletmek için: kovan review --pr {} --comments --wait";
    DoneLane => "DONE", "BİTTİ";
    // The screen. "Çalışma alanı" is a workspace here, so git's own word stays beside "çalışma ağacı".
    SettingsTitle => "Settings", "Ayarlar";
    SettingsWorktrees => "Worktrees", "Çalışma ağaçları (worktree)";
    SettingsWorktreesWhat => "KOVAN may give an agent a folder and a branch of its own.", "KOVAN bir ajana kendi klasörünü ve dalını açabilir.";
    SettingsLinks => "Links to heavy folders", "Büyük klasörlere bağlantı";
    SettingsLinksWhat => "Only folders that you name, only in a tree that KOVAN has made.", "Yalnızca adını verdiğiniz klasörler, yalnızca KOVAN'ın açtığı ağaçlarda.";
    SettingsNoEffect => "No effect while worktrees are forbidden.", "Çalışma ağaçları yasakken etkisi yok.";
    SettingsNotYet => "This KOVAN makes neither yet, so the switches have no effect.", "Bu KOVAN henüz ikisini de yapmıyor; anahtarların şimdilik etkisi yok.";
    SettingsAsk => "{}: allow it? y: yes · any other key: no", "{}: izin verilsin mi? e: evet · başka tuş: hayır";
    SettingsKeys => " ↑ ↓ Select   Enter Change   Esc Back", " ↑ ↓ Seç   Enter Değiştir   Esc Geri";
    SettingsUse => "Use", "Kullan";
    SettingsForbidden => "Forbidden", "Yasak";
    SettingsNobody => "nothing chosen yet", "henüz seçilmedi";
    SettingsPerson => "chosen by you", "sizin seçiminiz";
    SettingsByOwner => "held by the owner of this computer: {}", "bu bilgisayarın sahibi tutuyor: {}";
    SettingsByVariable => "held by the variable {}", "{} değişkeni tutuyor";
    SettingsVariableCannotAllow => "held by the variable {}: a variable can forbid and never allow", "{} değişkeni tutuyor: bir değişken yasaklayabilir, izin veremez";
    SettingsPath => "Your file: {}", "Dosyanız: {}";
    SettingsNotKnown => "This KOVAN does not know these keys and leaves them alone: {}", "Bu KOVAN şu anahtarları tanımıyor ve onlara dokunmuyor: {}";
    SettingsLimit => "These switches bind KOVAN. An agent that types git itself is not held back.", "Bu anahtarlar KOVAN'ı bağlar. git'i kendisi yazan bir ajanı durdurmaz.";
    SettingsLink => "a link stands in its place, and KOVAN does not follow one", "yerinde bir bağlantı duruyor; KOVAN bağlantı izlemez";
    SettingsNotAFile => "something else stands in its place", "yerinde başka bir şey duruyor";
    SettingsOwner => "it belongs to another account", "başka bir hesaba ait";
    SettingsOthersWrite => "others can write to it", "başkaları da yazabiliyor";
    SettingsTooLarge => "it is larger than 64 KiB", "64 KiB'tan büyük";
    SettingsNotToml => "it cannot be read as TOML", "TOML olarak okunamıyor";
    SettingsUnknownWord => "the word is neither \"use\" nor \"forbidden\"", "yazan sözcük \"use\" ya da \"forbidden\" değil";
    SettingsUnknownKey => "this KOVAN does not know the key {}, so everything is held", "bu KOVAN {} anahtarını tanımıyor; bu yüzden hepsi yasak";
    SettingsUnreadable => "it cannot be read or written: {}", "okunamıyor ya da yazılamıyor: {}";
    SettingsNoHome => "this computer names no home for your account", "bu bilgisayarda hesabınızın ev dizini kayıtlı değil";
    SettingsNoTerminal => "a switch is changed by a person at a terminal", "anahtarı bir kişi, terminal başında değiştirir";
    SettingsAgentAbove => "an agent has started this command; a switch is changed by a person", "bu komutu bir ajan başlatmış; anahtarı bir kişi değiştirir";
    SettingsChangedMeanwhile => "the file has changed since it was read; nothing was written, look again", "dosya okunduktan sonra değişmiş; hiçbir şey yazılmadı, yeniden bakın";
    SettingsNotReadBack => "it was written and does not read as chosen; run kovan settings", "yazıldı ama seçildiği gibi okunmuyor; kovan settings çalıştırın";
    SettingsNotOnDisk => "the switch has changed and counts now, but the disk has not confirmed it: {}", "anahtar değişti ve şu anda geçerli, ama disk bunu onaylamadı: {}";
    SettingsNeedsWorktrees => "no effect while worktrees are forbidden", "worktrees yasakken etkisi yok";
    SettingsBusy => "another change is under way; try again", "başka bir değişiklik sürüyor; yeniden deneyin";
    SettingsScreenTerminal => "settings --screen requires a terminal; use settings --json for a program", "settings --screen bir terminal ister; programlar için settings --json kullanın";
    SettingsUsage => "use kovan settings [--json|--screen], or kovan settings worktrees|links use|forbidden", "kullanım: kovan settings [--json|--screen] ya da kovan settings worktrees|links use|forbidden";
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
    // Home, the first screen. The lists of lines are split where they are drawn.
    HomeSmall => " KOVAN · enlarge window or q", " KOVAN · büyütün ya da q";
    HomePreview => "Preview   /   read only", "Önizleme   /   salt okunur";
    HomeReadOnly => " Read only", " Salt okunur";
    HomeTerminals => "Terminals", "Terminaller";
    HomeWorkspaces => "  Workspaces", "  Çalışma alanları";
    HomeAll => "All", "Tümü";
    HomeSsh => "Connect SSH", "SSH ile bağlan";
    HomeNew => "New agent", "Yeni ajan";
    HomeNewAgent => "  New {}   ← → Choose   Enter Next   Esc Cancel", "  Yeni {}   ← → Seç   Enter İleri   Esc Vazgeç";
    HomeNewFolder => "  Folder {}▏  Enter Next  Esc Back", "  Klasör {}▏  Enter İleri  Esc Geri";
    HomeNoFolder => "  No such folder {}▏  Esc Back", "  Böyle bir klasör yok {}▏  Esc Geri";
    HomeNewTask => "  Task {}▏  Enter Preview  Esc Back", "  Görev {}▏  Enter Önizle  Esc Geri";
    HomeNoTask => "  Not with - first or ';' last: {}▏  Esc Back", "  Başta - ya da sonda ';' olmaz: {}▏  Esc Geri";
    HomeNoAgent => "Neither claude nor codex is on the PATH.", "PATH üzerinde claude da codex de yok.";
    HomeShell => "New shell", "Yeni kabuk";
    HomeDemo => "Local demo", "Yerel demo";
    HomeShortcuts => "  ?  Shortcuts", "  ?  Kısayollar";
    HomeOpenButton => " [ Open ] ", " [  Aç  ] ";
    HomeKeys => "KEYS\n0–9     Filter by workspace\n↑ ↓     Select a terminal\nEnter   Open workspace\np       Read-only preview\nN       New agent\nn       Needs you\n/       Search\ns       Connect via SSH\n+ - =   Text size / reset (GNOME X11)\nw       Start or resume a shell\nd       Local demo\n,       Settings\nEsc     Back\nq       Quit",
        "TUŞLAR\n0–9     Çalışma alanına göre süz\n↑ ↓     Terminal seç\nEnter   Çalışma alanını aç\np       Salt okunur önizleme\nN       Yeni ajan\nn       Sizi bekleyenler\n/       Ara\ns       SSH ile bağlan\n+ - =   Yazı boyutu / sıfırla (GNOME X11)\nw       Kabuk başlat ya da sürdür\nd       Yerel demo\n,       Ayarlar\nEsc     Geri\nq       Çık";
    HomeFailed => "Could not read sessions.\nCheck the socket and tmux core.\nr   Retry\nq   Quit",
        "Oturumlar okunamadı.\nSoketi ve tmux çekirdeğini denetleyin.\nr   Yeniden dene\nq   Çık";
    HomeEmpty => "No local sessions yet.\nN   Start an agent\nw   Open a shell\ns   Connect to an SSH host\nd   Try three offline examples",
        "Henüz yerel oturum yok.\nN   Ajan başlat\nw   Kabuk aç\ns   SSH ile bir bilgisayara bağlan\nd   Üç çevrimdışı örneği dene";
    HomeNoMatch => "No matching panes.\nEsc   Clear filters\n0     All workspaces\nr     Refresh",
        "Eşleşen panel yok.\nEsc   Filtreleri temizle\n0     Tüm çalışma alanları\nr     Yenile";
    HomePaneGone => "Pane unavailable", "Panele erişilemiyor";
    HomePane => "PANE", "PANEL";
    HomeWorkspacePane => "WORKSPACE / PANE", "ÇALIŞMA ALANI / PANEL";
    HomeWorkspace => "WORKSPACE", "ÇALIŞMA ALANI";
    HomeProcess => "PROCESS", "PROGRAM";
    HomeState => "STATE", "DURUM";
    HomeOpen => "Open", "Aç";
    HomeMonitor => "Monitor", "İzle";
    HomeSshLine => "  SSH  {}▏   Enter connect · Esc cancel", "  SSH  {}▏   Enter bağlan · Esc vazgeç";
    HomePreviewKeys => " Enter {}   Esc Back", " Enter {}   Esc Geri";
    HomeEnterApply => "Enter Apply    ", "Enter Uygula    ";
    HomeEnterOpen => "Enter Open    ", "Enter Aç    ";
    HomeSearch => "  / {}   {}Esc clear", "  / {}   {}Esc temizle";
    HomeEmptyKeys => "  r Refresh   ? Keys   q Quit", "  r Yenile   ? Tuşlar   q Çık";
    HomeShortKeys => " Enter {}  / Find  ? Keys  q Quit", " Enter {}  / Ara  ? Tuşlar  q Çık";
    HomeFullKeys => " Enter {}  p Preview  / Find  ? Keys  q Quit", " Enter {}  p Önizle  / Ara  ? Tuşlar  q Çık";
    HomeUnread => "A workspace could not be read. r retries.", "Bir çalışma alanı okunamadı. r yeniden dener.";
    HomeStill => "This server does not answer now. r retries.", "Bu sunucu şu an yanıt vermiyor. r yeniden dener.";
    // It has to fit beside the list of workspaces in 80 columns.
    HomeAnyway => "Server does not answer. Enter: try anyway   r: read again", "Sunucu yanıt vermiyor. Enter: yine de dene   r: yenile";
    HomeInsideTmux => "Use a regular terminal to attach. You are already inside tmux.",
        "Bağlanmak için normal bir terminal açın. Şu an tmux içindesiniz.";
    HomeMoved => "Pane moved or closed. Select it again.", "Panel taşınmış ya da kapanmış. Yeniden seçin.";
    HomeExited => "Process exited. Choose a live pane.", "Program kapanmış. Çalışan bir panel seçin.";
    HomeCopyMode => "Pane in copy mode. Exit copy mode in its terminal first.",
        "Panel kopyalama kipinde. Önce kendi terminalinde bu kipten çıkın.";
    HomeAttachFailed => "Could not attach. Check the selected session.", "Bağlanılamadı. Seçili oturumu denetleyin.";
    // What the desk says when it can not open; Home shows it in its last row.
    DeskMoved => "Pane moved or closed", "Panel taşınmış ya da kapanmış";
    DeskExited => "Process exited", "Program kapanmış";
    DeskCopyMode => "Exit copy mode first", "Önce kopyalama kipinden çıkın";
    DeskOpen => "A KOVAN desk is already open for this server", "Bu sunucu için bir KOVAN masası zaten açık";
    DeskNoPane => "No live pane. Start a shell first.", "Çalışan panel yok. Önce bir kabuk başlatın.";
    DeskNarrow => "Widen terminal to 60 columns for desk", "Masa için terminali 60 sütuna genişletin";
    DeskClosed => "KOVAN desk closed unexpectedly", "KOVAN masası beklenmedik biçimde kapandı";
    OurColonies => "OUR COLONIES", "BİZİM KOLONİLER";
    OutsideColonies => "OUTSIDE COLONIES", "DIŞ KOLONİLER";
    // The preview before an agent starts.
    LaunchCard => "\nKOVAN  /  New task\n\n  Program  {}\n  Folder   {}\n  Task     {}\n",
        "\nKOVAN  /  Yeni görev\n\n  Program  {}\n  Klasör   {}\n  Görev    {}\n";
    LaunchNoTask => "none, the agent waits for you", "yok, ajan sizi bekler";
    LaunchShell => "The shell opens with a task label only.", "Kabuk yalnız görev etiketiyle açılır.";
    LaunchAgent => "The task becomes the initial prompt. The provider may charge for this run.",
        "Görev, ajana ilk ileti olarak gider. Sağlayıcı bu çalışma için ücret alabilir.";
    LaunchRests => "It starts without a first task. The provider may charge for what you ask it.",
        "İlk görev olmadan başlar. Sağlayıcı, ona soracaklarınız için ücret alabilir.";
    LaunchAsk => "Press Enter to launch or type q and Enter to cancel. ",
        "Başlatmak için Enter'a basın, vazgeçmek için q yazıp Enter'a basın. ";
    LaunchCancelled => "Cancelled.", "Vazgeçildi.";
    LaunchCreated => "Created {} {}. Work start is unconfirmed.", "{} {} açıldı. İşe başladığı henüz doğrulanmadı.";
    LastKept => "\nThe last \"{}\" is not running any more. Its layout was kept: {} windows, {} panes, saved {}.\nLater changes are not in it. Shells only: no program and no agent is started.\n\n  Enter  bring it back\n  n      begin empty\n\n> ",
        "\nSon \"{}\" artık çalışmıyor. Düzeni saklandı: {} pencere, {} panel, kayıt {}.\nSonraki değişiklikler içinde yok. Yalnız kabuklar açılır; hiçbir program ya da ajan başlatılmaz.\n\n  Enter  geri getir\n  n      boş başla\n\n> ";
    LastTaken => "Somebody has opened \"{}\" meanwhile. Nothing was brought back, and the kept layout is still there.",
        "Bu arada biri \"{}\" oturumunu açtı. Hiçbir şey geri getirilmedi; saklanan düzen yerinde duruyor.";
    LastOpen => "\nEnter opens it. ", "\nAçmak için Enter'a basın. ";
    LastStands => "\"{}\" stands and nobody is in it. The next kovan start opens it.",
        "\"{}\" hazır, içinde kimse yok. Sonraki kovan start onu açar.";
    LaunchTaken => "Nothing was started: {}\nAdd --shared to start all the same.",
        "Hiçbir şey başlatılmadı: {}\nYine de başlatmak için --shared ekleyin.";
    LaunchShellBegun => "{}: the shell is there. Open: {}", "{}: kabuk hazır. Açmak için: {}";
    LaunchBegun => "{}: {} has begun. Open: {}", "{}: {} başladı. Açmak için: {}";
    LaunchNeedsYou => "{}: {} asks something first. Answer there: {}", "{}: {} önce bir şey soruyor. Orada yanıtlayın: {}";
    LaunchAsks => "  It asks: \"{}\"", "  Sorusu: \"{}\"";
    LaunchEnded => "{} ended before it began: {}", "{} işe başlamadan kapandı: {}";
    LaunchNotKnown => "{}: not known in time whether {} has begun (last seen: {}). It goes on running. Look: {}",
        "{}: {} başladı mı, süresi içinde anlaşılamadı (son görülen: {}). Çalışmaya devam ediyor. Bakmak için: {}";
    LaunchShared => "Warning: an agent is open in this folder: {}.\nTwo agents in one folder can overwrite each other's files.\n\n",
        "Uyarı: Bu klasörde açık bir ajan var: {}.\nAynı klasördeki iki ajan birbirinin dosyalarının üzerine yazabilir.\n\n";
    LaunchUnchecked => "Could not check this folder for other agents: {}\n\n", "Bu klasörde başka ajan var mı, bakılamadı: {}\n\n";
    LaunchUnread => "Could not read {} pane(s) while checking for other agents.\n\n", "Başka ajanlara bakılırken {} panel okunamadı.\n\n";
    LaunchWhere => "{} in {} {}{}", "{}: {} {}{}";
    LaunchBelow => " (in a subfolder)", " (alt klasörde)";
    LaunchAbove => " (in a parent folder)", " (üst klasörde)";
    // The view of a Flow project. Commands and the kinds of its events are the words that a person types.
    FlowWorkers => "WORKERS", "ÇALIŞANLAR";
    FlowTasks => "TASKS", "GÖREVLER";
    FlowMail => "   MAIL · NAME@PID", "   POSTA · AD@PID";
    FlowUnread => "    {} UNREAD", "    {} OKUNMAMIŞ";
    FlowThread => " {}  /  {}    THREAD", " {}  /  {}    GÖREV KAYDI";
    FlowStale => " STALE, retrying (r now): {}   ·{}", " ESKİ, yeniden deneniyor (r hemen): {}   ·{}";
    FlowNobody => "Unassigned", "Atanmamış";
    FlowNoVersion => ", NO VERSION GIVEN", ", SÜRÜM BELİRTİLMEDİ";
    FlowVersion => "Version {}", "Sürüm {}";
    FlowRoute => "From {}   To {}   Attempt {}", "Kimden {}   Kime {}   Deneme {}";
    FlowServer => "Assigned tmux server PID {}", "Atanan tmux sunucusunun PID'i {}";
    FlowSmall => " Enlarge the terminal to list workers and tasks   q Quit", " Çalışan ve görevler için terminali büyütün   q Çık";
    FlowWorkerKeys => " Tab Tasks   q Quit   ↑↓ Select   + Ready", " Tab Görevler   q Çık   ↑↓ Seç   + Hazır";
    FlowNoTaskKeys => " Tab Workers   q Quit   r Refresh", " Tab Çalışanlar   q Çık   r Yenile";
    FlowTaskKeys => " Enter Open  Tab Crew  q Quit   ↑↓ Select", " Enter Aç  Tab Ekip  q Çık   ↑↓ Seç";
    FlowThreadKeys => " Esc Back   q Quit   ↑↓ Scroll   Home/End", " Esc Geri   q Çık   ↑↓ Kaydır   Home/End";
    FlowEnroll => "Enroll a worker in a shell", "Kabukta bir çalışan kaydedin";
    FlowSameServer => "Use the same -L or -S.", "Aynı -L ya da -S ile.";
    FlowStart => "Start a Flow thread in a shell", "Kabukta bir Flow görevi açın";
    FlowApart => "Board and handoff records", "Pano ve devir kayıtları";
    FlowSeparate => "stay separate from Flow.", "Flow'dan ayrı durur.";
    FlowHandoffs => "See kovan inbox for handoffs.", "Devirler için: kovan inbox";
    // Errors.
    ReadError => "Read", "Okuma";
    OpenError => "Open", "Açma";
    // The rail of a desk can have 21 columns. It reads again by itself; an opening wants Enter, in an open search, too.
    ReadLate => "No answer. Retrying.", "Yanıt yok. Deneniyor.";
    OpenLate => "No answer. Try Enter.", "Yanıt yok. Enter: aç";
    NewError => "New", "Yeni";
    WorkspaceUnavailable => "Workspace unavailable", "Çalışma alanı kullanılamıyor";
    WorkerStopped => "Snapshot worker stopped", "Anlık görüntü işçisi durdu";
    // Machine desk placeholders and offline reasons.
    Connecting => "Connecting…", "Bağlanıyor…";
    NoConnection => "No connection", "Bağlantı yok";
    LastSeen => "last seen", "son görülme";
    NoPanes => "No panes", "Panel yok";
    SshRefused => "ssh refused", "ssh reddetti";
    ViaRoute => "via {}", "{} üzerinden";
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

/// How many panes, in words: one is not many.
pub(crate) fn panes(count: usize, lang: Lang) -> String {
    let word = if count == 1 { Msg::PaneOne } else { Msg::Panes };
    format!("{count} {}", word.text(lang))
}

/// Puts the values into the braces of a catalog text, one after the other. A value is never read as a text with braces.
pub(crate) fn fill(text: &str, values: &[&str]) -> String {
    let mut parts = text.split("{}");
    let mut line = parts.next().unwrap_or_default().to_owned();
    for (i, part) in parts.enumerate() {
        line.push_str(values.get(i).copied().unwrap_or("{}"));
        line.push_str(part);
    }
    line
}

/// The state of a Flow task or worker, in capitals. English is the code itself; the Turkish words fit the same columns
/// (8 cells for a worker, 11 for a task). A code that is new here is shown as it is.
pub(crate) fn flow_state(code: &str, worker: bool, lang: Lang) -> String {
    let word = match code {
        _ if lang == Lang::En => "",
        "stale" => "ESKİ",
        "paused" => "DURDU",
        "overdue" => "GECİKTİ",
        "waiting" if !worker => "SIRADA",
        "recorded" => "KAYITLI",
        "seen" => "GÖRÜLDÜ",
        "accepted" => "ALINDI",
        "running" => "SÜRÜYOR",
        "needs_input" => "SORU VAR",
        "uncertain" => "BELİRSİZ",
        "cancelling" => "İPTALDE",
        "cancelled" => "İPTAL",
        "declined" => "REDDEDİLDİ",
        "result" => "SONUÇ VAR",
        "verified" => "DOĞRULANDI",
        "reviewed" => "İNCELENDİ",
        _ => state(code, false).map_or("", |word| word.text(lang)),
    };
    if word.is_empty() {
        code.replace('_', " ").to_uppercase()
    } else {
        word.to_owned()
    }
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

/// The words that a screen shows in both languages, without the ones that are names or keys: what was left untranslated.
#[cfg(test)]
pub(crate) fn untranslated(en: &str, tr: &str, names: &[&str]) -> Vec<String> {
    let words = |text: &str| -> std::collections::BTreeSet<String> {
        let plain = regex::Regex::new("\x1b\\[[0-9;?]*[A-Za-z]").unwrap();
        plain
            .replace_all(text, " ")
            .split(|c: char| !c.is_alphabetic())
            .filter(|word| word.chars().count() > 2)
            .map(str::to_owned)
            .collect()
    };
    const KEPT: [&str; 13] = [
        "KOVAN", "kovan", "SSH", "GNOME", "tmux", "Enter", "Esc", "Tab", "Home", "End", "PID",
        "demo", "DEMO",
    ];
    words(en)
        .intersection(&words(tr))
        .filter(|word| !KEPT.contains(&word.as_str()) && !names.contains(&word.as_str()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_goes_into_its_braces_and_is_no_template_itself() {
        assert_eq!(fill("{} in {}", &["{}", "b"]), "{} in b");
        assert_eq!(fill("no braces", &["a"]), "no braces");
        for &key in Msg::ALL {
            let braces = |lang| key.text(lang).matches("{}").count();
            assert_eq!(braces(Lang::En), braces(Lang::Tr), "{key:?}");
            let rows = |lang| key.text(lang).lines().count();
            assert_eq!(rows(Lang::En), rows(Lang::Tr), "{key:?}");
        }
    }

    #[test]
    fn flow_states_fit_their_columns_and_a_new_one_is_not_lost() {
        for code in [
            "stale",
            "paused",
            "overdue",
            "working",
            "idle",
            "blocked",
            "waiting",
            "done",
            "unknown",
            "background",
            "down",
        ] {
            let word = flow_state(code, true, Lang::Tr);
            assert!(
                word.chars().count() <= 8 && word != code.to_uppercase(),
                "{word}"
            );
        }
        for code in [
            "waiting",
            "recorded",
            "seen",
            "accepted",
            "running",
            "needs_input",
            "uncertain",
            "cancelling",
            "cancelled",
            "declined",
            "result",
            "verified",
            "reviewed",
            "stale",
            "overdue",
        ] {
            let word = flow_state(code, false, Lang::Tr);
            assert!(
                word.chars().count() <= 11 && word != code.to_uppercase(),
                "{word}"
            );
            assert_eq!(
                flow_state(code, false, Lang::En),
                code.replace('_', " ").to_uppercase()
            );
        }
        assert_eq!(
            flow_state("some_new_state", false, Lang::Tr),
            "SOME NEW STATE"
        );
    }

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

    /// The list of screens comes out of the code. One that was written by hand had left out `kovan review`.
    #[test]
    fn whoever_opens_a_whole_screen_has_both_languages() {
        fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.display().to_string();
                if path.is_dir() {
                    walk(&path, found);
                } else if name.ends_with(".rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    // In two pieces, so that this file is not one of them.
                    if text.contains(concat!("Enter", "AlternateScreen")) {
                        assert!(text.contains("Lang"), "{name} speaks one language");
                        found.push(name);
                    }
                }
            }
        }
        let mut found = Vec::new();
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        walk(&here.join("src"), &mut found);
        assert!(found.len() >= 8, "{found:?}");
    }
}
