[KOVAN](../../README.tr.md) / [Klavye](keyboard.md) / [Masa](desk.md) / [Makineler](machines.md) / [English](../iterm2.md)

# iTerm2 ön yüzü · önizleme (yayımlanmış bir sürümü yok)

İsteğe bağlı Python ön yüzü, kişisel çalışma alanlarını tmux denetim kipiyle iTerm2'nin kendi sekmeleri ve bölmeleri olarak açar. Yan panel (Toolbelt) sayfaları, rozetler, gelen kutusu bildirimleri ve oturum yazı boyutu düğmeleri vardır. Kalıcı iki panelli düzen için [terminal masasını](../machines.md#open-the-rail-in-iterm2) kullanın. Önizleme; terminaldeki her kısayolu, Flow eylemini ya da odak davranışını henüz karşılamaz. Bkz. [neler farklı çalışır](#burada-farklı-çalışan-tuşlar).

## Ön yüzün uyduğu kurallar

- Yalnızca KOVAN'ın JSON çıktılarını okur: `list`, `home --groups FILE --json`, `inbox --json`, `wait --json`, `machines FILE --json`, `machines FILE --config --json`, `history --json` ve Flow raporları. Bkz. [JSON arayüzleri](json-api.md).
- Sizin adınıza bir panele hiçbir zaman tuş göndermez.
- `tmux -CC` ile bağlanmak, yazabilen sıradan bir istemcidir: açtığı her bölme yazmayı kabul eder. Bu yüzden ön yüz `tmux -CC` bağlantısını **yalnızca** KOVAN'ın yazmaya izin verdiği yerde kullanır: `kovan desk --interactive` için olduğu gibi kişisel sunucunuzda ve `input = true` olan kişisel bilgisayarlarda (bkz. [Makineler](machines.md)). Bir etkinlik dosyasının yönettiği soket, sahibi yönetici dosyasında klavye izni vermedikçe yalnızca izlenir; KOVAN ona asla yazabilen bir istemci bağlamaz.
- Kalan her şey yalnızca okunur ve **asla `tmux -CC` ile bağlanmaz**: izleme görünümü, paylaşılan bir sunucu, yönetilen bir soket ya da `input = true` olmayan bir bilgisayar. Bunlar yalnızca KOVAN'ın kendi izleme görünümünde (`kovan desk`) ya da JSON'dan gösterilir. Bunun için salt okunur bir tmux istemcisi kullanılmaz, çünkü böyle bir istemci kendi salt okunur işaretini kaldırıp yazabilir.

## Canlı durum

AutoLaunch girişi kuruluysa iTerm2, durum döngüsünü yan panelle birlikte başlatır: 2 saniyede bir KOVAN'ın varsayılan sunucusu için `kovan list --json` okur ve bağlı her panelin rozetini (panel adı ve durumu) ve sekme rengini ayarlar. Yalnızca bu KOVAN çekirdeğinin o sunucuya bağladığı `tmux -CC` penceresindeki oturumlara dokunur; başka tmux pencereleri de içinde olmak üzere öteki iTerm2 pencerelerine dokunmaz. KOVAN sunucusu yokken Script Console'a tek satır yazar ve bekler. **KOVAN state** durum çubuğu bileşeni de kaydedilir: durumu her oturumda görmek için onu bir kez Settings > Profiles > Session > Configure Status Bar altında ekleyin.

## Tek komutla kurun

macOS'ta, derleme gereksinimleri kuruluyken kaynak kopyasında şunu çalıştırın. Bu, Python bütünleşmesini ve iTerm2 AutoLaunch girişini açıkça seçer.

```sh
KOVAN_ITERM2=1 bash Install.command
"$HOME/.local/share/kovan-iterm2/bin/kovan-iterm2" doctor
```

Yalın `bash Install.command` yalnızca çekirdeği ve terminal istemcisini kurar. Başka bir sürüm zaten kuruluysa yeni bir tam yol seçin. Önizleme, Dock'tan başlatmalar için KOVAN'ın yolunu `PREFIX/share/kovan-iterm2/kovan.path` içinde saklar. iTerm2'yi olağan biçimde yeniden başlattıktan sonra Script Console'a ve View > Show Toolbelt menüsüne bakın. Aynı yoldaki ilgisiz bir AutoLaunch betiği korunur.

- Hazır arşivlerde `integrations/` bulunmaz; öyle kurduysanız bir kaynak kopyasından `integrations/iterm2/install.sh --kovan "$HOME/.local/bin/kovan"` çalıştırın.
- Python API sizin seçiminizdir: `kovan-iterm2 doctor` kapalıysa söyler, kurulum onu asla açmaz.
- `integrations/iterm2/install.sh --uninstall [--prefix DIR]`, AutoLaunch girişini ve ön yüzün dosyalarını Çöp Sepeti'ne taşır (hiçbir şey silinmez; kurulumun yazmadığı bir AutoLaunch dosyasına dokunulmaz). Ön ekin tamamı, ancak onu kurulum oluşturduysa taşınır; `~/.local` gibi paylaşılan bir yerde yalnızca `venv/`, `bin/kovan-iterm2` ve `kovan.path` taşınır. Ardından iTerm2'yi yeniden başlatın.

## Gerekenler

- macOS ve Python API'si açık iTerm2 (Settings > General > Magic > Enable Python API). Python API, betiklerin terminalinizi okumasına ve yönetmesine izin verir: yalnızca çalıştırdığınız betiklere güveniyorsanız açın ve iTerm2'nin betik onayı sorularını açık tutun.
- `iterm2` Python paketi (2.13 ya da sonrası) ve Python 3.11 ya da sonrası.
- İki bilgisayarda da uyuşan KOVAN kurulumları. Her birini `kovan doctor` ile denetleyin. Ayrı olan `kovan-iterm2 doctor`; Python paketini, çekirdek programını, API ayarını ve AutoLaunch dosyasını denetler. Pencere testini ayrıca çalıştırın.

## Geliştirme kopyasını doğrulayın

`integrations/iterm2` içinde, PATH'inizde kurulu bir KOVAN varken `python3 -B -m unittest discover -s tests -t .` kullanın. Atlama nedenlerine ayrıntılı kipte bakın. Python API'si açık bir Mac'te `python3 -B tests/e2e_iterm2.py`, özel bir sunucuda geçici pencereler açar ve yeniden kullanımı, izlemenin ayrılığını ve temizliği denetler. Bu test, yan panelin her sayfasını denemez.

## Özellikler ve karşılıkları

| KOVAN | iTerm2 (hedeflenen) |
| --- | --- |
| Oturumlar, pencereler, paneller | KOVAN çekirdeğinin soketinde, iTerm2'nin tmux bütünleşmesiyle (`tmux -CC`) kendi sekmeleri ve bölmeleri; yalnızca yazmaya izin verilen yerde (kurallara bakın). Sekme başlığı tmux pencere adıdır; panelin etiketi (`@kovan-name`) bölmesinde görünür |
| Durumlar: çalışıyor, beklemede, bitti, sizi bekliyor, belirsiz, terminal, kapalı | Oturum rozeti, sekme rengi ve durum çubuğu bileşeni |
| İlgi: sizi bekliyor, bitti, kapalı | `inbox` sırasıyla bildirim |
| Okunmamış satırlar | Panele geçilene kadar sekmede okunmadı işareti |
| Görev (`@kovan-task`) ve sütun (`@kovan-lane`) | Rozetin ikinci satırı; sütun Pano sayfasında |
| Home, kenar çubuğu, masa listesi, görev panosu, Flow masası, gelen kutusu | Yan panelde web sayfaları; tuşları, sayfaya tıkladıktan sonra çalışır. `kovan-iterm2 start`, terminal kenar çubuğunu da ayrı bir bölmede açar: kayıtlı düzeni güncel tutan odur. `kovan-iterm2 home` ve `kovan-iterm2 sidebar` (değersiz), çalışan yan panelinizin kayıtlı Home ya da Sidebar sayfasını gösterir; onu özel kaydından bulur (0600, çıkışta silinir, canlı süreçle karşılaştırılır). Çalışan yan panel yoksa nasıl başlatılacağını söyler ve 2 ile biter. `kovan-iterm2 home ARGS`, KOVAN'ın kendi `home` komutudur. `kovan-iterm2 open` kendi sekmeleriyle bağlanır ve KOVAN'ın kenar çubuğu panelini asla başlatmaz |
| `kovan next` | Sizi bekleyen bir sonraki panele, yoksa biten panele geçer. Tuş ataması olarak da sunulur |
| `kovan browse URL` | `kovan-iterm2 browse URL`: macOS onu varsayılan tarayıcınızda açar (`/usr/bin/open`, asla bir kabuk değil); KOVAN'ın kendi tarayıcı penceresi yalnızca Linux'tadır. URL kuralı KOVAN'ınkiyle aynıdır: HTTPS ya da bu bilgisayardaki HTTP; kimlik bilgisi, boşluk ya da denetim karakteri olmadan. Başka her şey ya da URL verilmemesi 2 ile biter. Başkalarının sayfaları iTerm2 yan panelinde asla açılmaz |
| `kovan fleet HOST=FILE... --html` | `kovan-iterm2 toolbelt --fleet HOST=FILE` (bilgisayar başına yineleyin): yan paneldeki **KOVAN Fleet** sayfası, KOVAN'ın kaydedilmiş `inbox --json` dosyalarından ürettiği çevrimdışı sayfayı değiştirmeden gösterir; yalnızca KOVAN'ın sıkı Content-Security-Policy kuralını taşıyor ve betik içermiyorsa. `--fleet` olmadan bu sayfa yoktur |
| `kovan desk` (`-L`, `-S`, `-t` ile de) | `kovan-iterm2 desk`: yan paneldeki **KOVAN Desk** sayfası; tek sunucunun oturumları için `machines FILE --json` çıktısından yalnızca okunan bir liste (`-L` ya da `-S` yoksa, KOVAN'da olduğu gibi tmux'un varsayılan sunucusu; `-t` o oturumu öne alır). Sayfada form ve girdi yolu yoktur: aldığı hiçbir şey bir panele ulaşmaz |
| `kovan desk --groups FILE`, `kovan -S SOCKET desk --groups FILE --monitor` | Home sayfasının masa listesi, KOVAN'ın kendi `home --groups FILE --json` çıktısından; yalnızca okunur. `--monitor`, KOVAN'da olduğu gibi `-S` ve `--groups` ister |
| `kovan desk --machines FILE` | Dosyadaki bilgisayarların hepsi için `machine · session` gruplu Desk sayfası: yalnızca izlenen bilgisayar **RO** ile işaretlenir ve satırları `%` ile biter; ulaşılamayan bilgisayar **OFFLINE** olarak listede kalır |
| `kovan desk --interactive` | Yazabileceğiniz bir bölme (`tmux -CC`), yalnızca kişisel sunucuda; etkinlik dosyasının yönettiği bir sokette KOVAN'ın kendi iletisiyle reddedilir |
| Terminal yakınlaştırma (GNOME Terminal'de Ctrl+ / Ctrl- / Fit) | `kovan-iterm2 zoom larger\|smaller\|reset\|fit`: yazı boyutu o oturum için bir kez ayarlanır ve pencere çerçevesi korunur; böylece ızgara değişir ve masa, GNOME Terminal'deki gibi ayırıcısını yeniden yerleştirir. iTerm2'nin kendi Cmd+ / Cmd- tuşları ızgarayı korur, pencereyi büyütür. Yakınlaştırma ve Fit için masayı kendi penceresinde açın: bir `tmux -CC` penceresinin sekmesi olarak ızgarası yazıya değil o pencereye uyar |
| `kovan desk --machines FILE` | Makineler listesi. Yazma yalnızca `input = true` olan kişisel bilgisayarlarda; yönetilen soketler, sahipleri klavye izni vermedikçe yalnızca izlenir; ötekilerin hepsi yalnızca okunur |
| `kovan remote HOST` | `kovan-iterm2 remote [--print] HOST [NAME]`: KOVAN'ın kendi `ssh -t -- HOST kovan start NAME` komutunu (varsayılan `main`) çalıştıran yeni pencere; bilgisayar ve ad kuralları KOVAN'ınkidir. `--print` yalnızca yazar |
| `kovan machines FILE` | `kovan-iterm2 machines FILE`, bilgisayar başına bir pencere açar (kurallara bakın). `--json` ve `--list` onun yerine KOVAN'ın canlı listesini, şemasına ve dosyaya göre denetleyerek yazar; pencere açılmaz ve eksik sonuç KOVAN'daki gibi 1 ile biter. Dosyayı yalnızca KOVAN okur (`machines FILE --config --json`); ikisi de aynı dosyaları kabul eder ve reddeder. Bunun için fazla eski bir kovan adıyla söylenir. `ssh`, kısa adları öncelik sırasıyla sayabilir: yük taşımayan yoklamaya ilk yanıt veren pencereyi taşır ve yalnızca tanınan bir bağlantı hatasında sıradakine geçilir (KOVAN gibi). `colony` yalnızca pencereyi etiketler |
| `kovan roster`, `kovan transfer` | `kovan-iterm2 roster [--local] [--json]` ve `kovan-iterm2 transfer ...`, KOVAN komutunu değiştirmeden çalıştırır ve JSON'unu denetler: kadro satırları yalnızca okunur ve hiçbir zaman hedef olmaz; aktarma, aynı istek kimliği için tek alındısını yazar, reddedilirse standart çıktıya hiçbir şey yazmaz |
| `kovan doctor`, `kovan check-up` | `kovan-iterm2 doctor` ön yüzü denetler; `kovan-iterm2 check-up [--json] [--smoke]` önce KOVAN'ın kendi denetimini, sonra bunları çalıştırır ve ancak ikisi de hazırsa hazırdır |
| `kovan launch AGENT DIR TASK` | `kovan-iterm2 launch AGENT DIR TASK [--print]`: KOVAN'ın kendi önizlemesi, tmux dışında yeni bir iTerm2 penceresinde; Enter'a orada siz basarsınız (ön yüz hiçbir şey yazmaz). Sonra `kovan-iterm2 open -t SESSION` yeni oturumu iTerm2 sekmeleri olarak gösterir |
| `save-workspace`, `recover-workspace` | `kovan-iterm2 -L SERVER -t SESSION save-workspace NAME` olduğu gibi iletilir; `kovan-iterm2 -L SERVER recover-workspace NAME SESSION` KOVAN ile yeniden kurar, sonra iTerm2'yi tam o oturuma bağlar (`--no-attach` bağlanma komutunu yazar). `-L` ya da `-S` yoksa ikisi de KOVAN gibi çekirdeğin varsayılan sunucusunu izler |
| `kovan review`, `kovan browse` | İnceleme ekranı bir oturumda ya da yan panelde bir web sayfası; `browse` macOS görünümü kazanır |
| Yazı boyutu tuşları | iTerm2 yazı boyutu: Cmd +, Cmd -, Cmd 0 |
| Öteki komutlar (`list`, `classify`, `wait`, `task`, `lane`, `handoff`, `accept`, `cancel`, `restore`, `history`, `--via` ile birlikte `flow`, `--version`) | Komut satırı aynıdır; ön yüz sonuçlarını yukarıda belirtilen yerlerde gösterir |

Genel seçenekler `-L SERVER`, `-S SOCKET` ve `-t SESSION` olduğu gibi iletilir.

## tmux -CC: ayrılma, kapatma, yeni sekme

`tmux -CC` altında tmux ön ek tuşu etkin değildir: `Ctrl-b` paneldeki programa gider. Ön ek tuşlarının yerini iTerm2'nin kendi tmux menüsü alır:

- **Detach** (`tmux detach-client` ile aynı) her paneli ve içindeki programları çalışır bırakır. Ara vermek için bunu kullanın.
- **Sekmeyi ya da pencereyi kapatmak ayrılmak değildir.** iTerm2 gizlensin mi sonlandırılsın mı diye sorar; **sonlandırmak, tmux penceresini ve içinde çalışan programları bitirir.** İş sürecekse kapatmayın, ayrılın.
- `Ctrl-b c` menüdeki **New Tab**, `Ctrl-b z` ise bölmeyi büyütme karşılığıdır.
- `kovan-iterm2 [-L SERVER | -S SOCKET] [-t SESSION] keys detach|new-tab|zoom`; `Ctrl-b d`, `Ctrl-b c` ve `Ctrl-b z` işlerini tam o istemcinin iTerm2 tmux geçidinden yapar (yalnızca sabit tmux komutları; panele hiçbir şey yazılmaz). Tuşları geri istiyorsanız iTerm2'de atayın (Settings > Keys > Key Bindings). iTerm2'nin **View > Maximize Active Pane** komutu aynı tmux büyütmesini yapar.

KOVAN sunucusu yeniden başlayınca aynı panel kimlikleri başka panellere verilir. Ön yüz, sunucu ömürlerini PID ve başlama zamanıyla ayırır (KOVAN PIN'lerinin kullandığı kimlik): eski ömürde rozet almış her sekme **Stale: server restarted** ile işaretlenir ve yeni sunucunun bir paneli için asla kullanılmaz. Planlanan: iTerm2 yeniden başladıktan sonra `kovan-iterm2` komutunu yeniden çalıştırmak bağlanır ve rozetleri `list` çıktısından yeniden kurar.

Sidebar sayfası, bir düzen kaydedilmediğinde bunu, `kovan -L SERVER checkpoints` çıktısındaki oturum ve nedenle söyler. Kaydı siz kapattıysanız bir şey söylemez.

## Burada farklı çalışan tuşlar

Yan panel sayfaları betik içermez ve isteyebilecekleri tek şey bir panele geçmektir. Bu bilerek böyledir: ajanlarınızın adlarını ve görevlerini gösteren bir sayfa hiçbir şey başlatamaz ve değiştiremez. Bu yüzden terminal ekranlarının bazı tuşlarının burada başka bir yolu vardır:

| Terminalde | iTerm2'de |
| --- | --- |
| **Esc** aramayı ya da süzgeci temizler, konuşmayı kapatır | Sayfadaki **Clear** ve **Back** bağlantıları |
| İki ya da üç saniyede bir kendiliğinden yenilenme | **Refresh** bağlantısı ya da erişim tuşu **r**. Kendiliğinden yenilenen bir sayfa, yarım yazılmış aramayı silerdi |
| **?** herhangi bir tuşla kapanır | Yardım, tıklayınca ya da erişim tuşuyla yerinde açılıp kapanır |
| Home'da **w**, **d** ve **s**: kabuk, örnek, SSH | `kovan-iterm2 start`, `kovan-iterm2 demo`, `kovan-iterm2 remote HOST` |
| **+**, **-** ve **=** | Cmd +, Cmd - ve Cmd 0 ya da `kovan-iterm2 zoom` |
| Görev panosunda **1**–**4** ve **0** | Bir terminalde `kovan lane`. Pano yeni sütunu yenilenince gösterir |
| Kartta **Enter** paneline geçer ve panoyu kapatır | Panele geçer; pano yanında açık kalır |
| İncelemede **h** ve **l** satırları kaydırır | Yana kaydırın |
| Terminalin bildirimi kendi penceresini öne getirir | Bildirime tıklamak, arkasındaki pencereyi, yani tmux'a bağlanan pencereyi gösterebilir. Bekleyen paneli Inbox sayfası açar |
| Masada **n**: sizi bekleyenler | Kenar çubuğu sayfasındaki **Needs You** bağlantısı ya da onun erişim tuşu **n** |
| Home'da ve masada **N**: yeni ajan | Bir terminalde [`kovan launch`](workspace-recovery.md#görevi-önce-görün); başlamadan önce aynı önizleme |
| Home'da **p**: önizleme | Terminaldeki Home ekranında kalır |
| Home'da **,**: [ayarlar](cli.md#ayarlar) | Bir terminalde `kovan settings`. Ön yüzün hiçbir sayfası bir ayarı değiştirmez |
| Masada **F9** ve **F10**, ayrıca **Ctrl-b ←**: liste ile terminal arasında | Sayfaya ya da panele tıklayın. Ön yüz bunun için bir tuş atamaz |
| Örnekte **Enter**, **Tab** ve **q** | Örneğin kendi terminalinde çalışırlar, bir sayfada değil |
| `kovan flow PROJECT desk`, `jump` ve `watch` | Flow sayfası çalışanları, görevleri ve tek bir konuşmayı gösterir. `jump` ve `watch` terminalde kalır: `kovan-iterm2 flow PROJECT ...` |

## İlgili sayfalar

- [Klavye](keyboard.md)
- [Masa](desk.md) ve [Makineler](machines.md)
- [JSON arayüzleri](json-api.md)

<!-- en: 2ef9e719bc29 -->
