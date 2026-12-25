[KOVAN](../../README.tr.md) / [Belgeler](README.md) / [English](../cli.md)

# Komut başvurusu

Bu sayfa, 0.9.0-alpha.10 sürümünde `kovan --help` ile listelenen her komutu, alt komutların yardım ekranlarını (`kovan flow --help`, `kovan inbox --help`, `kovan review --help`) ve KOVAN'ın kendisi için başlattığı iç komutları anlatır. JSON alanlarının tek tek açıklaması [json-api.md](json-api.md), süreçlerin birbirine nasıl bağlandığı [architecture.md (İngilizce)](../architecture.md) sayfasındadır.

Yazım: köşeli ayraç isteğe bağlı bölümü, `A | B` ikisinden birini gösterir. Büyük harfli sözcüklerin yerine kendi değerinizi yazarsınız. `%ID`, `%5` gibi bir tmux panel kimliğidir. Kutulardaki yardım metinleri ve hata iletileri, programın İngilizce yazdığı biçimdedir.

## Genel biçim

Bir ajan programının yalnızca okunan görüntüsü için `claude agents --json` çıktısını `kovan observe claude` komutuna bağlayın ya da tek bir App Server bildirimini `kovan observe codex` komutuna gönderin. Ortak biçim için programın adından önce `--v2` ekleyin. `kovan observe --catalog`, herkese açık durumları ve istedikleri kanıtı listeler. `kovan observe --replay claude|codex`, çağıranın bağladığı tek bir olay geçmişini denetler. `kovan observe --timeline SOURCE`, tek bir konunun sıralı örneklerini okur; kaynaklar `kovan`, `herdr`, `orca`, `ruflo`, `ruflo-task` ve `t3`. Bkz. [yirmi etiketin haritası ve yeniden oynatma örneği (İngilizce)](../agent-state-v2.md).

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] VERB [ARGS...]
```

Sıra sabittir: önce sunucu seçimi, sonra `-t`, sonra komut. Başka bir yere yazılan seçenek sıradan bir değer olarak okunur ve çoğu zaman kullanım hatasıyla biter.

| Seçenek | Anlamı |
| --- | --- |
| `-L NAME` | KOVAN'ın kendi tmux çekirdeğiyle, `NAME` adlı tmux sunucusunu kullanır. |
| `-S SOCKET` | `SOCKET` yolundaki tmux sunucusunu kullanır. Yol tam olmalı, klasörü size ait olmalı ve grup ya da başkaları için yazma izni bulunmamalı; var olan soket de sizin olmalıdır. Henüz olmayan bir yol kabul edilir (ilk başlatma, çevrimdışı `history`). |
| `-t SESSION` | Tek bir oturumu tam adıyla seçer. `list`, `preview`, `open`, `next`, `desk`, `board`, `task`, `lane`, `wait`, `inbox`, `handoff`, `accept`, `cancel`, `restore`, `save-workspace` ve `history` komutlarından önce kabul edilir. |

Oturum adları, bilgisayar etiketleri, proje adları, çalışan adları, beceriler, görev ve istek kimlikleri aynı kurala uyar: 1–48 ASCII harf, rakam, `_` ya da `-`; `-` ile başlayamaz.

`-t` nasıl çözülür: `wait` ve `history` için KOVAN, aramadan doğrudan tam adı (`=NAME:`) hedefler. Öteki bütün komutlarda seçilen sunucudaki oturumları listeler ve tam o adda bir oturum yoksa `target session not found` ile biter.

`-L` ya da `-S` olmadan, tmux içinde çalıştırılan komut kendisini çağıran panele (`$TMUX_PANE`) bağlanır. tmux dışında, çekirdeğin varsayılan sunucusuyla konuşur.

KOVAN, `PATH` üzerinde `tmux` aramaz. Her sorgu çekirdeği `-u` ile çalıştırır; bu yüzden tmux çıktısı dil ayarından bağımsız olarak UTF-8'dir. Kullandığı çekirdek, programın yanına kurulmuş olandır (`bin/kovan` için `../lib/kovan/tmux`, değilse programın yanındaki ya da üstündeki `core/tmux`).

### Çıkış kodları

| Kod | Anlamı |
| ---: | --- |
| 0 | Başarılı. |
| 1 | Herhangi bir hata. İleti standart hataya `kovan: MESSAGE` olarak yazılır. Bilinmeyen komut adıyla söylenir; yakın bir komut varsa o da yazılır. Yanlış biçimde verilen değerler, o komutun kullanımını yazdırır. İkisi de yardımın tamamını yazmaz. |
| 124 | `wait` ve `launch --wait`: istenen durum görülmeden süre doldu. |

Bazı komutlar eksiksiz bir rapor yazar *ve ardından*, raporun bir bölümünün eksik olduğunu bildirmek için 1 ile biter: `inbox` (eksik), `machines` (bir bilgisayara ulaşılamadı) ve `fleet` (eksik bir anlık görüntü). İçeriğe güvenmeden önce her zaman çıkış koduna bakın.

Her tmux sorgusunun 3 saniyelik bir sınırı vardır. Bir şey oluşturan ya da değiştiren `start`, `launch` ve `task` gibi komutlarda, standart hata bir terminalse `list`, `inbox`, `checkpoints` ve `board --print` komutlarında da sınır 10 saniyedir; böylece insan bekler, betik erken haber alır. Bir ajanın ekranı her durumda 3 saniyede okunmalıdır. Süre dolunca komut `tmux client timed out` ile biter.

## Komut dizini

| Komut | Ne için? | Programların okuyacağı çıktı |
| --- | --- | --- |
| *(yok)* | tmux dışında Home, içinde kenar çubuğu | — |
| `home` | Çalışma alanı seçici | `home --groups FILE --json` |
| `desk` | Bağlanmadan izleme. Kişisel sunucuda canlı terminal için `--interactive` | — |
| `desk --machines` | Ayarlanmış bilgisayarlar için tek liste | — |
| `start`, `demo` | Yönetilen bir oturum oluşturma ya da sürdürme | — |
| `open`, `next` | Kenar çubuğu ekleme, ilgi bekleyen bir sonraki panele geçme | — |
| `list` | Tek bir oturumun panelleri | her zaman JSON |
| `snapshot` | Bir sunucudaki her panelin kimliği, durumu, nedeni ve okunma zamanı | her zaman JSON |
| `timeline` | Bir ajanın başladığından beri yaptıkları, kendi kancalarından | her zaman JSON |
| `question` | Bir ajanın şu anda sorduğu, ekranında durduğu gibi | her zaman JSON |
| `preview` | Bir panelin son satırlarını okuma | `--json` zorunlu |
| `classify` | Standart girdiden okunan ekranı sınıflandırma ya da içindeki soruyu alma | her zaman JSON |
| `report` | Çağıran panel için 30 saniyelik durum bildirme | — |
| `board`, `task`, `lane` | Yerel görev panosu ve panel bilgileri | — |
| `wait` | Bir panelin durumunu bekleme | `--json` |
| `inbox` | İlgi bekleyenler ve bekleyen devirler (dört saat ve daha eski devirler için `--stale`) | `--json` |
| `handoff`, `accept`, `cancel`, `restore`, `history` | Yerel devir defteri | `--json` |
| `fleet` | Kaydedilmiş gelen kutularını birleştirme | metin ya da `--html` |
| `machines`, `roster` | Ayarlanmış bilgisayarların canlı listesi, isteğe bağlı kadro (`--local` kayıtsız yerel ajan pencerelerini ekler) | `--json` |
| `transfer` | Bilgisayarlar arasında görev önerme | her zaman JSON |
| `flow` | Kişisel görev kuyruğu | JSON (`desk`, `watch`, `serve` dışında) |
| `review`, `browse`, `remote` | İsteğe bağlı git/GitHub, WebKit ve SSH yardımcıları | — |
| `settings` | KOVAN'ın neler yapabileceği ve buna kimin karar verdiği | `--json` |
| `--version`, `-V`, `--help`, `-h`, `help` | Sürüm ve yardım | — |
| `COMMAND --help`, `COMMAND -h` | O komutun genel yardımdaki kullanım satırları, kod 0. `demo`, `inbox`, `flow`, `machines`, `review` ve `doctor` kendi yardımlarını yazar | — |

---

## Oturumlar ve gezinme

### `kovan` (komutsuz)

```text
kovan
kovan -L NAME | -S SOCKET
```

- tmux içinde (`$TMUX_PANE` varsa ve `-L`/`-S` yoksa): `open` ile aynı.
- tmux dışında, sunucu seçeneği yoksa: `home` ile aynı.
- `-L` ya da `-S` ile, komut yoksa: `start` ile aynı (`main` oturumu, bağlanarak).

Örnek: `kovan`

### `home`

```text
kovan home
kovan [-L NAME | -S SOCKET] home --groups FILE [--json]
```

Yerel oturumlar ve paneller için önizlemeli, etkileşimli seçici. Home, paylaşılan sunucular için her genişlikte izleme görünümü açar. `kovan` ve `kovan-demo` sunucuları, soketlerini bir etkinlik dosyası yönetmiyorsa doğrudan yazmaya açılır.

`--groups FILE`, en çok 256 KiB'lik bir TOML dosyasıdır:

```toml
[[group]]
name = "Belgeler"      # benzersiz, dolu, denetim karakteri içermez
session = "studio"     # tmux oturumunun tam adı
windows = ["docs"]     # isteğe bağlı; gösterim sırasıyla pencere adları
```

Bir grubun almadığı paneller sonda, kendi oturum adlarının altında listelenir.

`--json`, gruplanmış listeyi bir kez yazıp çıkar: `{group, session, panes, unavailable}` nesnelerinden oluşan bir dizi; her panel `list` biçimindedir. Bu seçenek en sonda olmalıdır.

Örnek: `kovan home --groups workspaces.toml --json`

### `desk`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] desk [--groups FILE]
kovan [-L NAME | -S SOCKET] [-t SESSION] desk --interactive [--groups FILE]
kovan -S SOCKET desk --groups FILE --monitor
```

tmux dışında çalıştırın. Varsayılan kaynak `default` sunucusudur. `-t` verilirse etkileşimli kipte başlangıç paneli o oturumdan gelir.

- **Varsayılan izleme.** Kaynağa hiçbir istemci bağlanmaz. **/** ile arayın, **q** ile çıkın. **Enter** hiçbir zaman girdi göndermez.
- **Etkileşimli düzen.** En az 60 sütun bırakın. **F9** listeye, **F10** terminale geçer.
- **`--interactive`**, okuyup yazabilen sıradan bir istemci bağlar; yine `ignore-size` ile. Kaynak soketi bir [etkinlik dosyası](#etkinlik-ve-yalnızca-okunan-masa) yönetiyorsa `Managed desks are read-only. Use the authorized input client.` ile reddedilir. Yalnızca kişisel bir sunucuda kullanın.
- **`--monitor`**, `-S` ve `--groups` ister ve her zaman yalnızca listeyi gösterir. Hiçbir zaman bağlanmaz, 60 sütun istemez ve masa kilidi almaz.

Bir tmux sunucusu ve kullanıcı için tek masa olur: masa çalışırken `$XDG_RUNTIME_DIR/kovan/desk-PID` (ya da `~/.cache/kovan/desk-PID`; PID, kaynak sunucununkidir) kilit klasörü tutulur. İkinci bir masa `A KOVAN desk is already open for this server` ile biter.

**Pencere başlığı.** Etkileşimli ve yönetici düzenleri, terminalin pencere başlığını sağda görünen panelin adıyla `KOVAN • Desk — GROUP / PANE` yapar. Başlık, listedeki seçimi ve kaynak istemcideki başka geçişleri izler. Grup ve panel adları yazdırılabilir metne ve 40'ar karaktere indirilir. Panelin kendi başlığı asla aktarılmaz. Masa kapanınca, başlık yığını olan terminallerde önceki başlık geri gelir. Yalnızca listeyi gösteren izleme görünümü başlık koymaz.

**`KOVAN_DESK_TITLE`.** ` — ` işaretinden önceki bölüm sabit bir ön ektir, varsayılanı `KOVAN • Desk`. Etkileşimli ve yönetici düzenlerinde başka bir ön ek için `kovan desk` sürecinde `KOVAN_DESK_TITLE` ortam değişkenini ayarlayın. Değer yazdırılabilir metne ve 40 karaktere indirilir. Boş değer varsayılan demektir.

Masa, başlatıcısının pencereye verdiği başlığı değiştirir; örneğin `gnome-terminal --title` ile verileni. Açık bir masayı, ikincisini başlatmak yerine öne getirmek için pencere başlığından arayan bir başlatıcı, aradığı metni bu yüzden `KOVAN_DESK_TITLE` olarak vermelidir. Yoksa pencerenin adı `KOVAN • Desk — …` olur, eşleşme tutmaz ve ikinci bir başlatma denenir. Panel bölümü değiştiği için yalnızca ön eki eşleştirin.

Bu komut açık masayı öne getirir ya da aynı adla bir masa başlatır:

```sh
wmctrl -a 'KOVAN • Teams' ||
    gnome-terminal --title='KOVAN • Teams' -- env KOVAN_DESK_TITLE='KOVAN • Teams' \
        kovan -S /absolute/path/to/your/socket desk --operator --groups teams.toml
```

Hatalar: `Run desk from a regular terminal outside tmux`, `Widen terminal to 60 columns for desk`, `No live pane. Start a shell first.`, `Exit copy mode first`, `A KOVAN desk is already open for this server`, `Managed desks are read-only. Use the authorized input client.`

Örnek: `kovan -L kovan -t studio desk --groups workspaces.toml`

### `desk --machines`

```text
kovan desk --machines FILE [--mesh]
```

Bir [makineler dosyasındaki](#machines) bilgisayarların hepsi için tek liste. tmux dışında, `-L`, `-S` ya da `-t` olmadan, en az 60 sütunluk bir terminalde çalıştırın. `--mesh`, yalnızca okunan [kadroyu](#roster) ekler. Her `[[machine]]` kaydı başlangıçta yalnızca izler. `input = true` ayarını yalnızca yazmak istediğiniz kişisel bir bilgisayar için yapın. Yönetilen bilgisayarlar etkileşimli bağlanmayı her zaman reddeder.

Örnek: `kovan desk --machines machines.toml --mesh`

### `start`

Hazır bir görevle başlamak için tmux dışında `kovan launch AGENT DIR TASK` kullanın. `shell`, `codex` ya da `claude` seçin. Yeni oturumu açmak için önizlemede Enter'a basın. `--wait` ile [ajanın başlayıp başlamadığını](workspace-recovery.md#ajanın-başlayıp-başlamadığını-bilin) da söyler. Var olan bir oturumu kaydetmek için `kovan -L SERVER -t SESSION save-workspace NAME`, yeniden kurmak için `kovan -L SERVER recover-workspace NAME NEW_SESSION` kullanın. İki komut da `-L SERVER` yerine `-S SOCKET` kabul eder. Bkz. [başlatma ve kurtarmanın sınırları](workspace-recovery.md).

```text
kovan [-L NAME | -S SOCKET] start [--detach] [NAME]
```

`NAME` oturumunu (varsayılan `main`) oluşturur ya da sürdürür ve ilk penceresinde bir kenar çubuğu açar.

- Sunucu seçeneği yoksa oturum, boş ayarla (`-f /dev/null`) başlayan ayrı `kovan` sunucusunda yaşar. `-L` ya da `-S` ile o sunucuyu ve onun olağan ayarını kullanır.
- Sunucu seçeneği verilmedikçe tmux içinde reddedilir (`already inside tmux; use kovan open in this window`).
- `--detach` yoksa standart girdi de çıktı da terminal olmalıdır. KOVAN sonra oturuma bağlanır.
- Son sunucu gitmiş ve `NAME` düzeni saklanmışsa önce onu [geri getirmeyi önerir](workspace-recovery.md#bir-çökmeden-sonra).
- O anki pencerede kenar çubuğu varken oturumun durum satırı oraya götüren tuşları yazar: `Ctrl-b ←  Sidebar`. Pencerede kenar çubuğu yoksa, ister kapatılmış ister paneli sonlandırılmış olsun, `kovan open  Sidebar` yazar. Kenar çubuğu gelince ipucu kalkar. `kovan start NAME` ile sürdürmek, o anki pencerede kenar çubuğunu yeniden açar. Eski bir oturumun satırı ancak hâlâ KOVAN'ın yazdığı satırsa yenilenir. Değiştirdiğiniz `status-right-length` korunur; ipucu yalnızca bu uzunluk en az 48 hücreyse eklenir. Ölmüş ama ekranda duran bir kenar çubuğu paneli, kenar çubuğu sayılmaz.
- KOVAN'ın oluşturmadığı bir oturumun kullandığı ad `name already in use by an unmanaged session` ile reddedilir. Bütün panelleri kapanmış yönetilen bir oturumu sürdürmek yeni bir kabuk paneli ekler.

`--detach` ile çıktı: `KOVAN session NAME ready`.

Örnek: `kovan start --detach studio`

### `demo`

```text
kovan demo [--detach]
kovan demo --help
```

`kovan-demo` sunucusundaki çevrimdışı `demo` oturumunu başlatır ya da onarır: üç örnek panel (`design-system`, `api-tests`, `release-notes`) ve her pencerede bir kenar çubuğu. Ağ erişimi yoktur, ajan başlatılmaz.

Örnek: `kovan demo --detach`

### `open`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] open
```

Yoksa, o anki (ya da hedeflenen) pencerenin soluna bir kenar çubuğu ekler. tmux dışında ya `-t` verin ya da tek oturumu olan bir sunucu kullanın; yoksa `use -t SESSION or run kovan open inside tmux` ile biter. Aynı andaki başlatmalar `$XDG_RUNTIME_DIR/kovan` (ya da `~/.cache/kovan`) altındaki bir kilitle sıraya girer; en çok 4 saniye beklenir.

Kapatılan kenar çubuğu kendiliğinden açılmaz. **q** ya da **Esc** ile kapatmak, bağlı bir istemcinin tmux ileti satırında `Sidebar closed. Run kovan open to bring it back` yazar. Dışarıdan sonlandırılan bir kenar çubuğu bu iletiyi gösteremez. `kovan start` ile yapılan oturumlar onun yerine durum satırındaki ipucunu tutar.

Örnek: `kovan -L kovan -t studio open`

### `next`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] next
```

Etkin panelden sonra gelen ve `blocked` durumunda olan ilk panele geçer. Yoksa `done` durumundaki bir sonraki panele geçer. O da yoksa `No other pane needs attention.` yazar ve 0 ile biter. Geçmek, seçili paneli ve pencereyi değiştirir; hiçbir panele yazmaz.

Örnek: `kovan next`

### `list`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] list
```

Tek bir oturumun kenar çubuğu dışındaki panellerini tek bir JSON dizisi olarak yazar (`--json` seçeneği yoktur). Her öğede `id`, `name`, `window`, `agent`, `kind`, `state`, `detail`, `active`, `task`, `lane` ve etkinlik alanları `pane_state`, `codename`, `job_count`, `activity_status`, `activity_observed_at`, `state_source`, `state_reason` bulunur. Bkz. [json-api.md](json-api.md#list) ve [etkinlik ve yalnızca okunan masa](#etkinlik-ve-yalnızca-okunan-masa).

```sh
$ kovan -L kovan -t studio list
[{"pane_state":"unknown","codename":null,"job_count":null,"activity_status":"disabled","activity_observed_at":null,"state_source":"pane","state_reason":"terminal process","id":"%0","name":"bash %0","window":"0 work","agent":null,"kind":"terminal","state":"unknown","detail":"terminal process","active":true,"task":"","lane":""}]
```

### `snapshot`

```text
kovan [-L NAME | -S SOCKET] snapshot [--names] [--clients] [--views] [--operator] [--follow]
```

Varsa isteğe bağlı `host` alanı, bağlantılar ve sunucu yeniden başlatmaları arasında bilgisayarları ayırmaya yardım eder. Yönetici görüntüleri de, izin tek oturumla sınırlı olsa bile aynı ipucunu içerir. Alan yoksa bu okuma için bilgisayar bilinmiyordur; bilgisayarın değiştiği anlamına gelmez. Kopyalanmış bilgisayarlar KOVAN'a özgü ipucunu paylaşabilir ve uzak bir uç yalan söyleyebilir. SSH anahtarlarını denetlemeyi sürdürün.

Canlı terminallerin yanında ajan durumlarını çizen bir istemci için, sunucunun tamamını anlatan sürümlü tek bir JSON nesnesi yazar. Her panel tam kimliğini (sunucu, oturum, pencere, panel ve ajanın süreci), nedeniyle birlikte durumunu, okunma zamanını ve kanıtın yaşını taşır; hepsi tek geçişten gelir. Hiçbir şeyi değiştirmez. `--names`, içinde her metin bulunabilen oturum, pencere ve panel etiketlerini ekler; görev başlığı, bildirim metni, komut ya da ekran satırı hiçbir zaman yer almaz. Çıktı her zaman JSON'dur, `--json` de kabul edilir. `-t SESSION` almaz. Başarısızlıkta JSON yazmadan 1 ile biter. [Alanlar](json-api.md#snapshot)

Bağlı bir terminalin o anki panelini, yerel tmux istemcisinin PID'siyle bulmak için `--clients` kullanın. İstemciye uyan satır yoksa bir sonraki eşleşmeye kadar durum göstermeyin. Bu seçenek adları açmaz ve girdiye izin vermez.

Bir insanın görebileceklerini sınırlayan bir [yönetici izni](../machines.md#an-operator-desk-across-two-hosts) varsa `--operator` kullanın. Belgede, `operator-inventory` çıktısındaki gibi yalnızca izin verilen oturumların panelleri ve istemcileri bulunur. Tam bu soket için okunabilir özel bir izin yoksa komut 1 ile biter ve hiçbir şey yazmaz.

### `timeline`

```text
kovan [-L NAME | -S SOCKET] timeline PIN
```

Bir ajanın başladığından beri yaptıklarını; durumu, başlangıcı ve bitişi olan bölümler halinde yazar. Ajanın [kancalarını](live-events.md#açın) ister. Onlar yoksa bütün süre tek bir `unknown` bölümüdür. `PIN`, [`snapshot`](#snapshot) çıktısındaki `pin` alanından gelir: `SERVER.STARTED.SESSION.WINDOW.PANE.PID`. [Alanlar](json-api.md#timeline)

### `question`

```text
kovan [-L NAME | -S SOCKET] question PIN
```

Claude Code ya da Codex'in şu anda gösterdiği soruyu yazar: bir izin, bir seçim ya da başlangıçtaki bir soru; komutu ve seçenekleriyle birlikte. Kanca istemez, yalnızca okur ve yanıt verme yolu yoktur. `PIN`, [`timeline`](#timeline) için olanın aynısıdır. Kopyalama kipi, kaydırılmış bir ajan, okunamayan bir ekran ve bilinen ajanı olmayan bir panel, JSON yazmadan 1 ile biter; çünkü orada bekleyen bir soru olabilir. [Alanlar ve sınırlar](json-api.md#question)

### `preview`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] preview %ID --json [--lines N]
```

[list](#list) çıktısından bir panel kimliği kullanın. Varsayılan olarak en çok 40 mantıksal satır okunur; `--lines` ile 1–500 arasında bir sayı verebilirsiniz. Önizleme ekran geçmişini ve hassas terminal çıktısını içerebilir. Odağı ve kopyalama kipini değiştirmez, tuş göndermez. Bulunamayan panel, kenar çubuğu ya da seçilen oturumun dışındaki panel, JSON yazmadan 1 ile biter. Bkz. [JSON alanları](json-api.md#preview).

### `classify`

```text
kovan classify --agent NAME [--title TITLE]
kovan classify --agent NAME --question
```

Standart girdiden görünen bir ekranı (UTF-8, en çok 1 MiB) okur ve yerleşik algılama kurallarıyla `{"state": ..., "detail": ...}` yazar. `NAME`; `claude`, `codex` ya da `gemini` gibi bir ajan adı veya kısa adıdır. Bilinmeyen ajan `unknown`/`unknown_agent` verir. Seçeneklerin sırası sabittir.

```sh
$ printf 'Allow command?\n' | kovan classify --agent codex
{"detail":"live_strong_blocker","state":"blocked"}
```

`--question` ile o ekrandaki [soruyu](json-api.md#question) ya da `null` yazar. Bilinmeyen ajan ve konuşmanın eski bir bölümünü gösteren ekran 1 ile biter. Claude Code için ekran, `tmux capture-pane -e` çıktısındaki biçim bilgilerini içerebilir.

### `report`

```text
kovan report AGENT STATE
kovan report clear
```

Bildirilen panelin içinde, `-L`/`-S` olmadan çalıştırın (yoksa: `run this command in the relevant tmux pane`). `AGENT` tanınan bir ajan adı olmalıdır. `STATE`; `working`, `blocked`, `idle` ya da `done`. Bildirim panelde `@kovan-report` = `UNIX_MS/AGENT/STATE` olarak saklanır ve 30 saniye geçerlidir. `clear` onu kaldırır.

Örnek: `kovan report codex blocked`

### `hook`

```text
kovan hook claude|codex
kovan hook --print claude|codex
```

İlk biçimi, ajanın kancası kendi panelinin içinden çağırır. Standart girdiden tek bir kanca belgesi (JSON, en çok 4 MiB) okur ve paneldeki tek bir kaydı, `@kovan-hook`, günceller. Kayıtta sayılar ve sabit sözcükler vardır: istek, yanıt, araç adı, yol ya da programa ait kimlik yoktur. Ajan kancalarını beklediği için komut hiçbir şey yazmaz, en geç 200 ms sonra biter ve tanımadığı belgeler için de 0 döner. Panelin ajan süreci kendi üst süreçlerinden biri değilse hiçbir şey kaydetmez.

`--print`, bir insanın ekleyeceği ayarı gösterir; hiçbir dosyaya yazmaz. `snapshot` bu kaydı ekranla birleştirir. Kurallar, eşleme ve ölçülenler [canlı olaylar](live-events.md) sayfasındadır.

## Görev panosu

### `board`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] board [--print]
```

Yapılacak, yapılıyor, inceleme ve bitti sütunlu etkileşimli pano. Tuşlar: seçmek için oklar ya da **h**/**j**/**k**/**l**, panele geçmek için **Enter**, sütun sabitlemek için **1**–**4**, kendiliğinden yerleşime dönmek için **0**, yenilemek için **r**, çıkmak için **q** ya da **Esc**. `--print` ya da terminal olmayan bir girdi/çıktı, onun yerine düz metin özet yazar. Kendiliğinden yerleşim: çalışan → yapılıyor, sizi bekleyen ya da kapalı → inceleme, biten → bitti, kalan her şey → yapılacak.

Örnek: `kovan board --print`

### `task`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] task %ID TITLE
kovan [-L NAME | -S SOCKET] [-t SESSION] task --clear %ID
```

Oturumdaki canlı bir panelde `@kovan-task` seçeneğini yazar ya da kaldırır. `TITLE`: 1–120 karakter, denetim karakteri yok. Baştaki ve sondaki boşluklar atılır.

Örnek: `kovan task %3 "Kurulum rehberini denetle"`

### `lane`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] lane %ID todo|doing|review|done|auto
```

Panodaki sütunu (`@kovan-lane`) sabitler. `auto` sabitlemeyi kaldırır.

Örnek: `kovan lane %3 review`

## Bekleme ve ilgi

### `wait`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] wait %ID --until STATE[,STATE...] [--timeout-ms N] [--json]
```

Bir panele, durumu verilenlerden biri olana kadar her 100 ms'de bir bakar. `%ID` sonrasındaki seçenekler her sırada, ama her biri yalnızca bir kez yazılabilir.

| Seçenek | Anlamı |
| --- | --- |
| `--until` | Zorunlu. Virgülle ayrılmış farklı durumlar: `idle`, `working`, `background`, `waiting`, `blocked`, `done`, `down`, `unknown`. |
| `--timeout-ms N` | Milisaniye olarak süre, yalnızca rakam, varsayılan 30000. `0` hemen süre dolmuş sayılır. |
| `--json` | Metin yerine JSON nesnesi yazar. |

Home ile `inbox` ve `wait` komutlarının metin çıktısı `blocked` için `SİZİ BEKLİYOR`, `idle` için `BEKLEMEDE` yazar. `blocked` bir panel, ancak soruyu bulan kural onun bir izin olduğunu biliyorsa `ONAY BEKLİYOR` görünür; bugün bunlar Claude Code için iki kuraldır. Süre dolduğundaki son gözlem de böyledir. Aramalarda, `--until` seçeneğinde ve JSON'da özgün durum adlarını kullanın. Betiklerde `--json` kullanın. Çıkış kodları değişmez.

Bekleme; panelin sunucusuna (PID, başlama zamanı, oturumun oluşturulma zamanı), oturuma, pencereye, panelin PID'sine ve Linux'ta sürecin başlama zamanına bağlıdır. Panel değiştirilir, yeniden başlatılır ya da taşınırsa bekleme 1 ile biter. İzlenirken kapanan panel `down` sayılır. Eşleşme, bildirilmeden önce ikinci bir okumayla doğrulanır: panel aynı kimliği, komutu, kipi, başlığı, pencere adını, oturum adını ve çıktı sırasını korumalı ve yeniden aynı duruma girmelidir. Bir bakıştan kısa süren değişiklikler kaçabilir.

Durum, [etkinlik ve yalnızca okunan masa](#etkinlik-ve-yalnızca-okunan-masa) bölümündeki birleşik durumdur: arka planda süren bir iş, boşta görünen bir paneli `working` yapabilir; etkinlik kanıtı eksik ya da eski olan boş bir panel `unknown` görünür. Açıkça yazılan `--until unknown`, durumu doğrulanamayan canlı bir panelle eşleşebilir. Okunamayan ekran (`snapshot unavailable`) hiçbir zaman eşleşmez, `--until unknown` ile bile: bekleme sürer ve süre dolunca bu ayrıntıyı bildirir. `unknown` eşleşmesini asla iş verme izni saymayın.

Kapsam: `-t` ile o oturum. tmux içinde seçenek yoksa çağıran panelin oturumu. Öteki durumda sunucudaki bütün oturumlar.

| Kod | Çıktı |
| ---: | --- |
| 0 | Standart çıktıda `%ID STATE` metni ya da JSON nesnesi. |
| 124 | Standart hatada `%ID timed out (last observation: STATE)` metni, panel bildirdiyse `, DETAIL` ile; ya da standart çıktıda JSON nesnesi. |
| 1 | Hatalı değerler, olmayan panel, kenar çubuğu paneli, değiştirilmiş hedef. JSON yazılmaz. |

```sh
$ kovan -L kovan -t studio wait %0 --until idle --timeout-ms 300 --json
{"detail":"terminal process","elapsed_ms":300,"id":"%0","matched":false,"state":"unknown","timed_out":true}
$ echo $?
124
```

### `inbox`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] inbox [--all] [--stale] [--json]
kovan inbox --help
```

`kovan inbox --help` şunu yazar:

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] inbox [--json] [--all]
Show blocked panes, exited panes, pending handoffs and completed work.
Use --all for every session on this socket, or -t SESSION for one session.
Reading this report leaves focus, tasks and handoff acknowledgements unchanged.
```

Gelen kutusu önce sizi bekleyen panelleri, sonra kapananları, devirleri, ardından biten işleri, başarısız turları ve gönderilmemiş yazıyı listeler. Her grup içinde oturuma ve kimliğe göre sıralar. Taslağın metnini, özel notları ya da sınıflandırma ayrıntılarını hiçbir zaman içermez. `--all` sunucudaki bütün oturumları kapsar ve `-t` ile birlikte kullanılamaz. Her seçenek, sırası önemli olmadan bir kez yazılabilir.

Her devir yaşını (`age_ms`, oluşturulmadan okunmaya kadar) ve `needs_review` bilgisini taşır. `pending` bir devir dört saat sonra, `assigning`, `expired` ya da `orphaned` bir devir hemen bakılmalıdır. `--stale` yalnızca bakılması gereken devirleri bırakır ve panel satırlarını çıkarır; çalışan, boşta ve belirsiz sayılarını korur. Hiçbir isteği geri çevirmez, kabul etmez ya da silmez. Fleet için dışa aktarırken `--stale` kullanmayın.

Eksiksizse 0 ile biter. Bir oturum, bir panelin görüntüsü ya da defter okunamadıysa rapor yine `complete: false` ile yazılır (metinde `INCOMPLETE` ve `!` satırları), sonra komut 1 ile biter.

```sh
$ kovan -L kovan -t studio inbox
KOVAN  INBOX   ·   studio   ·   1 item
PENDING   studio  h1797375551939000001  %0 → %2  ·  verify  ·  0h 0m  ·  Write the CLI reference
0 working   ·   0 STANDBY   ·   3 unknown   ·   * active pane
```

### `fleet`

```text
kovan fleet HOST=FILE [HOST=FILE...] [--html]
```

Kaydedilmiş 1–64 `inbox --json` dosyasını çevrimdışı birleştirir. `HOST` oturum adı kuralına uyar ve benzersiz olmalıdır. `FILE`, en çok 4 MiB'lik sıradan bir dosya olmalıdır (bağlantı olamaz). Sona yazılan `--html`, kısıtlayıcı Content-Security-Policy içeren tek başına bir sayfa üretir. Yaş, görüntünün `captured_ms` alanından ve yerel saatten hesaplanır. Herhangi bir görüntüde `complete: false` varsa yazdıktan sonra 1 ile biter.

```sh
kovan -L kovan inbox --all --json > studio.json
kovan fleet studio=studio.json
```

Her bilgisayar, görüntüsünün kapsamını (`all` ya da `session`) gösterir. Bekleyen devirler `age_ms` ve `needs_review` bilgisini, alındığı andaki haliyle gösterir. Eski görüntülerde bulunmayan bilgi `unknown` görünür.

## Devir defteri

Bu komutlar görev bilgisini özel, yerel bir deftere yazar. Hiçbir zaman bir panele yazmazlar. Kabul yalnızca panelin `@kovan-task` seçeneğini yazar. `--json` kullanılırsa **son** değer olmalıdır. Değişiklik yapan komutlar değişen tek kaydı, `history` bir dizi yazar. Metin biçimi `ID STATE STAGE SESSION FROM → TO TASK`, ardından girintili ikinci satırda nottur. Durumların geçişi [architecture.md (İngilizce)](../architecture.md#handoff-states) sayfasındadır.

### `handoff`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] handoff %FROM %TO --note TEXT [--stage STAGE] [--json]
```

Gönderen panelin o anki görev başlığını alıcı panele öneren `pending` bir kayıt oluşturur.

- `%FROM` ve `%TO`: oturumdaki iki farklı canlı panel, kopyalama kipinde olmayan.
- Gönderenin bir görev başlığı olmalıdır (1–120 yazdırılabilir karakter, `;` ile bitmeyen). Alıcının görevi ve açık başka bir devri olmamalıdır.
- `--note`: 1–1000 yazdırılabilir karakter (denetim ya da yazı yönünü değiştiren karakter olmaz).
- `--stage`: `discover`, `build` (varsayılan), `verify` ya da `decide`.

Örnek: `kovan -t studio handoff %0 %2 --note "Seçenekleri denetle" --stage verify --json`

### `accept`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] accept ID [--json]
```

Kayıtlı başlığı alıcı panele yazar ve kaydı `accepted` olarak kapatır; `restore` ile oluşturulmuş kayıtta `restored` olur. Kayıt kapalıysa, alıcı panel, pencere, sunucu ya da süreç değiştiyse veya panelin zaten başka bir başlığı varsa reddedilir. Niyet (`assigning`) panele yazılmadan önce saklanır; bu yüzden yarıda kalan bir kabul güvenle yinelenebilir.

Örnek: `kovan -t studio accept h1797375551939000001`

### `cancel`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] cancel ID [--json]
```

Açık (`pending` ya da `assigning`) bir kaydı `cancelled` yapar. Hiçbir panel değişmez. `-L`, `-S` ya da `-t` ile kayıt o sunucuya ve oturuma ait olmalıdır (`wrong server or session`). Onlar olmadan, sunucusu kapanmış olanlar da içinde, her kayıt için çalışır.

Örnek: `kovan cancel h1797375551939000001`

### `restore`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] restore ID %TO [--json]
```

Kabul edilmiş ya da geri getirilmiş bir devrin görevini, açık başka bir devri olmayan boş ve canlı bir panel için yeni bir kayda (`parent` = `ID`) kopyalar ve hemen uygular. Yeni kayıt `restored` olarak biter. Kayıt açıksa ya da geri çevrilmişse veya alıcının görevi ya da açık bir devri varsa reddedilir. Geri getirilen panel yalnızca başlığı alır, konuşmayı asla almaz.

Örnek: `kovan -t studio restore h1797375551939000001 %3 --json`

Bir geri getirme yarıda kalırsa `kovan history --json` çalıştırın. `parent` alanı ilk kimliğe eşit olan alt kaydı bulun ve alıcı paneline bakın. Hâlâ `assigning` ise aynı yazmayı tamamlamak için `kovan -t studio accept CHILD_ID` çalıştırın. İstekten vazgeçmek için `cancel CHILD_ID` kullanın; zaten yazılmış bir başlık yerinde kalır. İkinci bir geri getirme, açık bir isteğin yerini alamaz.

### `history`

```text
kovan [-L NAME | -S SOCKET] [-t SESSION] history [ID] [--json]
```

Defteri, çalışan bir tmux sunucusu olmadan okur. `-t` ile yalnızca saklanan oturum adı `SESSION` olan kayıtlar gelir. `ID` ile yalnızca o kayıt gelir (yoksa `handoff not found` ve 1). JSON her zaman bir dizidir.

Örnek: `kovan history --json`

## Makineler

### `machines`

```text
kovan machines FILE [--json]
kovan machines FILE --config --json
kovan machines --help
```

Ayarlanmış her uca aynı anda sorar (her isteğin 7 saniyelik sınırı vardır) ve her birindeki bütün oturumların panellerini yazar. Bir bilgisayara ulaşılamadıysa yazdıktan sonra 1 ile biter. Metin biçimi önce `NAME · online|unavailable`, ardından `NAME/PIN SESSION LABEL STATE` satırlarını yazar. İlk sütun, `transfer` komutunun kullandığı hedeftir.

`--config --json` dosyayı aynı biçimde okuyup denetler, kayıtlarını yazar ve kimseye bağlanmaz. Kendisi bağlanan bir istemcinin dosya için ikinci bir ayrıştırıcıya ihtiyacı kalmaz. [Alanlar](json-api.md#machines-file---config---json)

`FILE`; 64 KiB'den küçük, sıradan bir TOML dosyasıdır ve 1–16 `[[machine]]` tablosu içerir:

| Anahtar | Kural |
| --- | --- |
| `name` | Zorunlu; oturum adı kuralı; büyük-küçük harf ayrımı olmadan benzersiz. |
| `ssh` | İsteğe bağlı SSH hedefi: `host` ya da `user@host`; ASCII harf, rakam, `.`, `_`, `-`; harf ya da rakamla başlar. |
| `program` | İsteğe bağlı, yalnızca `ssh` ile. `/kovan` ile biten tam yol; karakterler `A-Z a-z 0-9 / . _ -`; `.` ya da `..` bölümü olmaz. |
| `socket` | İsteğe bağlı yerel soket yolu. Tam yol; `;` ve denetim karakteri olmaz. `ssh` ya da `server` ile birlikte kullanılamaz. |
| `server` | İsteğe bağlı tmux sunucu adı, varsayılan `kovan`. |
| `input` | İsteğe bağlı doğru/yanlış. Varsayılan `false`. Bu uca etkileşimli bağlanmak için `true` yapın. |

Bilinmeyen anahtarlar reddedilir. Her yol (ssh, socket, server) benzersiz olmalıdır. SSH, `BatchMode=yes`, `ConnectTimeout=4` ve canlı tutma iletileriyle çalışır. `KOVAN_SSH_CONFIG` verilirse bir dosyanın tam yolu olmalıdır ve `ssh -F` olarak iletilir.

Örnek: `kovan machines machines.toml --json`

### `roster`

```text
kovan [-L NAME | -S SOCKET] roster [--local] [--json]
```

`PATH` üzerindeki `mesh-list --json` komutunu çalıştırır (7 saniyelik sınır) ve her koltuğu `codename · role · backend · offline|ready|present` olarak ya da temizlenmiş satırları JSON dizisi olarak yazar. Kadro satırı hiçbir zaman seçilemez ve ona bağlanılamaz.

`--local` (iki seçenek her sırada olabilir) ayrıca yerel tmux sunucusunun bütün oturumlarını tarar (`-L`/`-S`, yoksa varsayılan sunucu) ve adı `T` + sayı + `-` + kod adı olan her pencere için bir satır ekler; örneğin `T3-reviewer`. Bunun için kod adı oturum adı kuralına uymalı, kadroda zaten bulunmamalı, panel erişilebilir olmalı ve `shell` dışında tanınan bir ajan çalıştırmalıdır. Bu satırlar `CODENAME · local only · unregistered` yazar. JSON'da `registered: false`, `agent_ready: false`, `alive: false`, `role: "local-only"`, `terminal_backend: "tmux"`, `pane_present: true` ve `session` taşırlar; kadro satırları `registered: true` alır. `--local` yine `mesh-list` ister. Yerel satır hiçbir yetki vermez: seçilemez ve hiçbir zaman hazır sayılmaz.

Örnek: `kovan roster --local --json`

### `transfer`

```text
kovan transfer FILE FROM TO --id REQUEST --note TEXT [--stage STAGE]
```

Gönderen panelin görev başlığını başka bir bilgisayardaki boş bir panele önerir. `FROM` ve `TO`, `machines` çıktısındaki tam `MACHINE/PIN` hedefleridir ve iki farklı bilgisayarda olmalıdır. `REQUEST` oturum adı kuralına uyar ve komutun yinelenebilmesini sağlar: aynı kaynak, aynı istek kimliği ve aynı içerikle yinelemek saklanan alındıyı döndürür; farklı içerik reddedilir. Öneri, alıcı tarafa standart girdiden JSON olarak gider. Alıcı, orada kabul edilmesi gereken `pending` bir devir saklar.

Tek bir alındı yazar: `{"request","id","to","state"}`. Alıcı reddettiyse (`destination refused the proposal; ...`) ya da alındı gelmediyse (`no confirmed receipt; check destination history before retrying with the same ID`) 1 ile biter.

Örnek: `kovan transfer machines.toml east/123.1700000000.0.0.0.456 west/789.1700000001.0.0.2.999 --id review-01 --note "Toplamları karşılaştır" --stage verify`

## Flow

`kovan flow --help` şunu yazar:

```text
kovan [-S SOCKET | -L SERVER] flow [--via FILE HOST] PROJECT ACTION
  enroll NAME SKILL %PANE        Register one current pane for one skill
  pause NAME | resume NAME       Control new assignments
  submit ID ORIGIN SKILL TITLE   Submit once, route only to a ready worker
  status | tick | show ID        Inspect, refresh scheduling, or open a thread
  mail NAME | read ID NAME SEQ   List unread events or acknowledge through SEQ
  quiet NAME FROM TO             Mute alerts between UTC hours (0 0 clears)
  seen|accept|decline|started|heartbeat|cancel|stopped|verify ID ACTOR ATTEMPT
  ask|answer ID ACTOR ATTEMPT TEXT
  result ID WORKER ATTEMPT ok|failed|partial SUMMARY EVIDENCE
  retry ID ORIGIN ATTEMPT NEW_ID  Reassign closed unsuccessful work once
  watch NAME SECONDS             Refresh queue and show new alerts
  serve NAME SECONDS             Opt in to fixed inventory checks only
  jump NAME                      Focus an enrolled local pane
  desk                           Compact read-only project view
No agents are started and no prompt is typed. See docs/flow.md.
```

Değer verilmeden çalıştırılan `kovan flow` da bu yardımı yazar ve 0 ile biter. Her eylem, durum klasöründe özel bir kilit altında çalışır ve yalnızca okumuyorsa defteri tek adımda kaydeder. Adım adım anlatım [flow.md](flow.md) sayfasındadır.

| Eylem | Kurallar | Çıktı |
| --- | --- | --- |
| `enroll NAME SKILL %PANE` | `NAME` ≠ `system`. Panel canlı olmalı ve kenar çubuğu olmamalıdır. Bağlı pencereler yüzünden iki kez görünen panel reddedilir. Yeniden kaydetmek, çalışanın açık bir görevi yoksa bağlantıyı değiştirir. | Çalışan |
| `pause NAME`, `resume NAME` | `resume` bağlı paneli yeniden denetler. | Çalışan |
| `submit ID ORIGIN SKILL TITLE` | `ORIGIN` ≠ `system`. `TITLE` 1–120 yazdırılabilir karakter. Aynı isteği yinelemek saklanan işi döndürür. Farklısı `request ID conflict` ile biter. | İş |
| `status` | Yalnızca okur. | Rapor |
| `tick` | Geciken işleri işaretler, sonra bekleyenleri dağıtır. | Rapor |
| `show ID` | Yalnızca okur. | İş |
| `mail NAME` | Yalnızca okur. | Posta |
| `read ID NAME SEQ` | `NAME` için `ID` işindeki okuma yerini `SEQ` numarasına ilerletir. `SEQ`, `NAME` adına yazılmış bir olay olmalıdır. | İş |
| `quiet NAME FROM TO` | UTC saatleri 0–23. `FROM > TO` gece yarısını aşar. `0 0` hiç susturulmaz demektir. | `[FROM,TO]` |
| `seen`, `accept`, `decline`, `started`, `heartbeat`, `cancel`, `stopped`, `verify` `ID ACTOR ATTEMPT` (`verify` ayrıca `--subject WORD`) | `ATTEMPT`, işin denemesine eşit olmalıdır. `accept` ve `started`, çalışanın panelinin hâlâ boşta ve bağlı olduğunu da denetler. `verify`, sonuçtaki `WORD` sözünün aynısını ister; sonuçta yoksa verilmez. | İş |
| `ask`/`answer ID ACTOR ATTEMPT TEXT` | `TEXT` 1–1000 yazdırılabilir karakter. | İş |
| `result ID WORKER ATTEMPT STATUS SUMMARY EVIDENCE [--subject WORD]` | `STATUS`; `ok`, `failed` ya da `partial`. `SUMMARY` en çok 1000, `EVIDENCE` en çok 512, `WORD` en çok 128 karakter. Kayıtlı bir başlangıç gerekir. Aynısını yinelemek kabul edilir, farklısı reddedilir. | İş |
| `retry ID ORIGIN ATTEMPT NEW_ID` | Yalnızca işi veren, yalnızca `cancelled`, `declined` ya da `verified` olup `ok` olmayan deneme için. İş başına tek yeniden deneme. | İş |
| `jump NAME` | Çalışanın paneline geçer. Yalnızca yerel. | `{"pane":"%N"}` |
| `desk` | Terminalde etkileşimli görünüm (2 saniyede bir yenilenir; **Tab** sütun değiştirir, **Enter** konuşmayı açar, **Esc** döner, **r** yeniler, **q** çıkar). Terminal değilse ya da `--via` ile düz metin tablo. | metin |
| `watch NAME SECONDS`, `serve NAME SECONDS` | 1–3600 saniye çalışır: saniyede bir `tick`, ardından sessiz saatler dışında `NAME` için gelen her yeni iletiyi tek bir JSON satırı olarak yazar. `serve`, `inventory` becerisi olan etkin bir çalışan için yerleşik sayım işini de yapar. Yalnızca yerel. | JSON satırları |

İşin durum geçişleri ve her eylemi kimin yapabileceği [architecture.md (İngilizce)](../architecture.md#flow-ledger) sayfasındadır.

`--via FILE HOST`, eylemi bir makineler dosyasındaki `HOST` bilgisayarına, `machines` ile aynı kanaldan, standart girdide JSON dizisi olarak gönderir. Yanıt isteği geri okumalı, iş eylemlerinde aynı projeyi ve iş kimliğini taşımalıdır. Yoksa komut `delivery unconfirmed; inspect the same task ID before retrying` ile biter. Uzaktaki düzenleyicinin reddi `coordinator refused request` verir; düzenleyici nedeni söylüyorsa ardından `conflict`, `busy`, `unavailable` ya da `repeated` gelir. Eski bir düzenleyici daha az neden söyler. `watch`, `serve` ve `jump` uzaktan reddedilir.

Örnek: `kovan -L kovan flow studio submit docs1 author review "Kurulum rehberini denetle"`

## İsteğe bağlı araçlar

### `review`

```text
kovan review [--staged] [--json]
kovan review --pr NUMBER [--repo OWNER/REPO] [--json]
kovan review --prs [--repo OWNER/REPO] [--json]
kovan review --open [BRANCH] [--base BRANCH] [--repo OWNER/REPO] [--title TEXT] [--body-file FILE] [--draft]
kovan review --pr NUMBER --comments [--after PLACE] [--wait [--timeout-ms N]] [--everybody] [--repo OWNER/REPO] [--json]
kovan review --help
```

`kovan review --help` şunu yazar:

```text
kovan review                     Unstaged changes, and the names of new files
kovan review --staged            Staged changes
kovan review --pr NUMBER [--repo OWNER/REPO]   GitHub pull request
kovan review --prs [--repo OWNER/REPO]         Up to 50 open pull requests
kovan review --pr NUMBER --comments [--wait]   What was written about it, for the agent that opened it
kovan review --open [BRANCH]     Read a branch that is on GitHub, then open a pull request
Add --json to any review command for one JSON document without the viewer.
Local reviews cover the entire repository. ␉ marks a tab and ␍ marks a carriage return.
GitHub views use the configured gh CLI. Pipe output for plain text.
```

İnceleme ekranı yalnızca okur. Git'in henüz tanımadığı **yeni dosyalar** değişikliklerin üstünde durur; yalnızca adları yazılır, içlerindekiler hiçbir zaman gösterilmez. En çok 200 ad ve geriye kaç tane kaldığı görünür. `.gitignore` ile dışarıda bırakılan dosyalar burada da yoktur. GitHub biçimleri `gh` CLI'yi çağırır. `--json` ile komut, terminalde bile [tek bir JSON belgesi](json-api.md#review---json) yazar. Çıktı bir boruya gidiyorsa `KOVAN · ...` başlıklı düz metin yazılır.

Örnek: `kovan review --staged | less`

#### Pull request açma

`kovan review --open`, bir pull request'in göstereceğini gösterir ve onu siz `yes` yazdıktan sonra açar. Yalnızca terminalde çalışır; sizin yerinize yanıt veren bir seçenek yoktur.

1. **KOVAN hiçbir şeyi göndermez (push).** Dal GitHub'da olmalıdır. `BRANCH` verilmezse bu klasörün dalıdır; GitHub'da sizdekinden başka bir commit varsa komut bunu söyler ve biter.
2. **GitHub'ın kendi farkını okursunuz**: taban (`--base` ya da varsayılan dal) ile dal arasında. Ekrandan **q** ile çıkın. Ctrl-C durdurur.
3. **Sonra dışarı gidecek her şey ekranda durur:** depo ve onu kimlerin okuyabildiği, taban ve dal, commit'in tam numarası, commit'ler, dosyalar, başlık ve metin. Ne kadarına baktığınızı ve GitHub'ın satırlarını göstermediği dosyaları da söyler.
4. **`yes` yazın.** Başka her şey hiçbir şey açmaz ve sorudan önce yazılan sayılmaz. Siz okurken dal değişirse hiçbir şey açılmaz.

Tek commit başlığı ve metni verir. Birden çoksa `--title` yazın. Görünmeyen işaretler içeren başlık ya da metin reddedilir. İki dal da aynı depoda olmalıdır; çatal (fork) için `gh pr create` kullanın. Bu, gözü açık bir yoldur, kilit değildir: `gh` kullanabilen bir ajan, isteği bu yol olmadan da açabilir.

#### Açan ajan için yorumlar

`kovan review --pr NUMBER --comments`; incelemeleri, satır yorumlarını ve isteğin altındakileri en eskiden başlayarak yazar. Son satırında devam edilecek yer durur: `--after PLACE` ile her biri bir kez gelir. Düzenlemeler ve bir konuşmanın çözülüp çözülmediği bildirilmez.

Ajan bunu `--wait` ile arka planda kendisi çalıştırır. Yeni bir şey gelince ya da istek birleştirilince veya kapanınca biter; bunu ajana kendi programı söyler. KOVAN 45 saniyede bir bakar ve ajanın paneline hiçbir şey yazmaz.

| Kod | Anlamı |
| ---: | --- |
| 0 | Yazıldı. `--wait` ile: yeni bir şey var ya da istek birleştirildi veya kapandı. |
| 124 | Süre dolana kadar yeni bir şey yok (`--timeout-ms`; verilmezse bir saat). |
| 1 | Böyle bir istek yok ya da GitHub art arda üç kez yanıt vermedi. |

- Yalnızca depoya yazabilenler gösterilir ve beklemeyi yalnızca onlar bitirir. `--everybody` hepsini gösterir; o yoksa ötekiler sayılır.
- Dışarıdan gelen her satır `| ` ile başlar. Bu, GitHub'dan gelen bir bilgidir, bu bilgisayarın başındaki kişinin sözü değildir.
- Ajanın kendi yanıtları da geri gelir. Yanıt verdikten sonra yeni yeri kullanın.

Örnek: `kovan review --pr 17 --comments --wait --after 20261223100000.3-20261223110000.9`

### `browse`

```text
kovan browse [URL]
```

Yalnızca Linux. Birlikte gelen GTK/WebKit penceresini `python3 -I -B` ile çalıştırır. HTTPS'yi ve bu bilgisayardaki HTTP adreslerini kabul eder. Python 3, GTK 3 ya da WebKit2GTK 4.1 eksikse neyin gerektiğini söyleyerek biter.

Örnek: `kovan browse https://example.org`

### `remote`

```text
kovan remote [--print] HOST [NAME]
```

`ssh -t -- HOST kovan start NAME` çalıştırır (varsayılan `main`). `HOST`; ASCII harf, rakam, `.`, `_`, `-` içeren bir kısa ad ya da `user@host` olmalıdır. `--print` komutu yalnızca yazar.

Örnek: `kovan remote --print build-box studio`

## Kurulum denetimi

```text
kovan doctor [--json] [--smoke]
kovan check-up [--json] [--smoke]
```

İki ad da aynı çevrimdışı denetimi yapar. Varsayılan rapor; birlikte gelen tmux sürümünü, kabuğun komutu bulup bulmadığını, etkileşimli terminali ve isteğe bağlı araçların olup olmadığını denetler. İnsan için yazılan rapor programların yollarını gösterir, JSON göstermez. Ayrı tek bir tmux oturumunu başlatmak, incelemek ve kapatmak için `--smoke` ekleyin. Hiçbir zaman kullanıcının bir oturumuna bağlanmaz. Ortamda, bir ajanın oturumuna benzeyen ve KOVAN'ın tanımadığı bir ad varsa `session` bildirimi adı söyler, değeri asla söylemez. [Neden? (İngilizce)](../../SECURITY.md#the-session-of-an-agent)

JSON şeması 1; `version`, `os`, `arch`, `ready` ve bir `checks` dizisi içerir. Her öğede `id`, `status`, `message` ve `fix` bulunur. Yalnızca `fail` durumu `ready` alanını yanlış yapar ve 1 kodunu döndürür. Bilgi ve isteğe bağlı bildirimlerle kod 0 olur. PATH'te bulunan bir program yine de oturum açmanızı isteyebilir. [Dağıtım rehberi (İngilizce)](../distribution.md)

## Ayarlar

```text
kovan settings [--json|--screen]
kovan settings worktrees|links use|forbidden
```

İki anahtar vardır: `worktrees` ve `links`. **İkisi de `forbidden` (yasak) ile başlar.** Bir ajana kendi git worktree'sini verebilecek ileriki bir KOVAN içindirler. Bu sürüm ikisini de yapmaz; bu yüzden anahtarların henüz bir etkisi yoktur.

Seçeneksiz yazılan komut, her anahtar için neyin geçerli olduğunu ve buna kimin karar verdiğini gösterir; hiçbir şey yazmaz. İkinci biçim bir anahtarı sizin için değiştirir. Bir terminal ister ve onu bir ajan başlattıysa reddeder. Dosyada tek bir sözcüğü değiştirir. Notlar, sıra ve KOVAN'ın tanımadığı anahtarlar olduğu gibi kalır.

**Sizin dosyanız**, bilgisayarın hesabınız için kayıtlı tuttuğu ev klasöründeki `.config/kovan/settings.toml` dosyasıdır:

```toml
worktrees = "forbidden"
links = "forbidden"
```

`HOME` ve `XDG_CONFIG_HOME` değişkenlerine bakılmaz; çünkü bir proje, içinde çalışan herkes için değişken belirleyebilir. Bir depodaki, görevdeki ya da ajan raporundaki hiçbir şey bir anahtarı değiştirmez.

**Bilgisayarın sahibi**, root'a ait `/etc/kovan/settings.toml` dosyasına `forbidden` yazarak bir anahtarı kilitleyebilir. Orada `use` yazması hiçbir şeye izin vermez. KOVAN'ın tanımadığı bir anahtar ikisini de kilitler; çünkü yazım hatası olan bir satır da kilit niyetiyle yazılmıştır. `KOVAN_WORKTREES=forbidden` ve `KOVAN_LINKS=forbidden` aynı işi tek bir komut için yapar. Bu değişkenlerdeki başka her söz de yasaklar.

**Kuşku varsa yasaktır ve nedeni söylenir:** TOML olmayan, başka bir hesaba ait olan, başkalarının yazabildiği, 64 KiB'tan büyük olan ya da bir bağlantı (link) olan dosya sayılmaz. `kovan` klasörü de bağlantı olamaz. `~/.config` klasörünün kendisini bir git deposunda tutuyorsanız dosyada ne yazacağına o depo karar verir.

`worktrees` yasakken `links` anahtarının etkisi yoktur.

Bu anahtarlar KOVAN'ı bağlar. Ajan ise sizin haklarınızla çalışır: dosyanızı kendisi yazabilir, bu komutu başka bir panelinize yazabilir ve `git worktree` komutunu kendisi çalıştırabilir. Root'un kilidi ilk ikisine karşı dayanır, üçüncüsüne karşı dayanmaz.

`--json`; `version`, `path`, `owner_path`, `unknown` ve `switches` alanlarını yazar. Her anahtarda `name`, `state` (`use` ya da `forbidden`), `in_effect` (KOVAN'ın bunu şu anda yapıp yapamayacağı), `held_by` (`nobody`, `person`, `owner` ya da `variable`), `fault` ve `variable` bulunur. `fault` ya null'dır ya da dosyanın neden sayılmadığını söyler: `link`, `not_a_file`, `wrong_owner`, `others_can_write`, `too_large`, `not_toml`, `unknown_word`, `unknown_key`, `unreadable` ya da `no_home`.

[Home](keyboard.md) ekranında **,** tuşu aynı iki anahtarı bir ekran olarak gösterir. `--screen` yalnızca o ekranı açar; kendisine ayrılmış bir terminali olan pencereler içindir. **q** ya da **Esc** onu kod 0 ile bitirir. Terminal yoksa kod 1 olur.

Örnek: `kovan settings worktrees forbidden`

## Sürüm ve yardım

```text
kovan --version | -V      # "kovan 0.9.0-alpha.10" yazar; KOVAN_BUILD_REVISION ile derlendiyse ardından " (COMMIT)",
                          # KOVAN_BUILD_ID de verildiyse " (COMMIT, build ID)", revizyon yoksa " (build ID)";
                          # ID = 1-64 karakter, A-Z a-z 0-9 . _ + -; başka her şey dışarıda bırakılır
kovan --help | -h | help  # genel yardımı standart çıktıya yazar, kod 0
```

## İç komutlar

KOVAN bu komutları kendisi için başlatır. Beklenen ortamda çalışıp çalışmadıklarını denetlerler ve değişmez bir arayüz değildirler.

| Komut | Başlatan | Görevi |
| --- | --- | --- |
| `sidebar $SESSION:@WINDOW` | `open` | Kenar çubuğunu çalıştırır. Kendi PID'si panelin PID'si değilse reddeder. |
| `sample N` | `demo` | Çevrimdışı tek bir örnek paneli (N = 0, 1, 2). |
| `internal-rail SOCKET FILE` | `desk` | Özel masa sunucusundaki liste. |
| `internal-machines FILE local\|mesh` | `desk --machines` | Makinelerin listesi. |
| `machine-welcome` | `desk --machines` | Sağda yer tutan panel. |
| `machine-inventory` | `machines`, makine masası | Seçilen sunucunun listesini JSON olarak yazar. |
| `machine-join PIN --interactive` | makine masası | Açık bir yazma isteği ister. PIN'i yeniden denetler, yönetilen soketleri reddeder ve `-E -f ignore-size` ile bağlanır. `detach-on-destroy` ayarı `on` olmayan oturumu reddeder: tmux, oturum bitince terminali ve sonraki tuşu başka bir oturuma taşırdı. KOVAN buna bağlanma başlarken bakar; ayarı sonra biri değiştirirse eski tehlike geri gelir. Kendi görünümü buna bağlı değildir. |
| `machine-join PIN --interactive --own-window` | terminal | PIN'i verilen tek bir panelin özel görünümünü açar. Asıl oturumun yönetici klavye izni varsa `--interactive` yerine `--operator` kullanın. |
| `machine-join PIN --interactive --own-window --follow-pane` | terminal | Bir kabuk için aynısı: içinde programlar gelip giderken görünüm panelde kalır. |
| `machine-join PIN --interactive --own-window --fit` | terminal | Aynısı; başka kimse bakmıyorken panel bu terminalin boyutunu alır. |
| `machine-receive PIN` | `transfer` | Standart girdiden bir öneri okur, alındı ya da kod 0 ile `refused` yazar. |
| `machine-flow` | `flow --via` | Standart girdiden JSON dizisi okur ve Flow'un yanıtını yazar. |

### Bağımsız klavye görünümü

Listedeki altı sayılık PIN ile `kovan -S SOCKET machine-join PIN --interactive --own-window` kullanın. Çıkmak için Ctrl-] tuşlarına basın; bir yapıştırmanın ortasındaysa önce onun bitiş işareti gönderilir. `--own-window` olmadan, paylaşılan olağan bağlanma değişmez.

Bağımsız görünüm paneli renkleri, biçimleri, çizgileri ve şekliyle birlikte imleciyle, terminalin genişliğine kesilmiş olarak gösterir. Daha küçük bir terminalde panelin sonunu ve her zaman imleci gösterir; dar terminal imleçle birlikte yana kayar. Okunan metindeki bağlantılar, başlıklar ve pano istekleri geçmez. Görünüm, bir tuştan birkaç milisaniye sonra kaynağa yeniden bakar; hiçbir şey değişmiyorken daha seyrek, ama en az 0,4 saniyede bir. Yalnızca program yazarken saniyede en çok on iki görüntü gösterir. Bir tuş ya da terminalin yeni boyutu onu hemen uyandırır. Klavye baytlarını doğrudan bağlı panele iletir. Terminalinizden, programın istediği imleç tuşu ve fare kipleri istenir; üstte satır ya da solda sütun kesilmişse fare kipleri kapalı kalır. Kaynakta oturum ya da bağlı istemci oluşturmaz, seçimi ya da boyutu değiştirmez ve tmux ön ek komutu sunmaz. Başka bir istemci, bu klavyenin yönünü değiştirmeden pencere değiştirebilir.

Shift+Page Up, yalnızca bu görünüm için panelin geçmişine bakar. Page Up, Page Down, oklar, Home ve End orada gezinir; son satır kaç satır geride olduğunuzu söyler. Başka her tuş yalnızca şimdiye döner ve gönderilmez, çünkü görmediğiniz bir şeyi yanıtlayabilirdi: Enter, bu arada açılmış bir menüde işaretli olanı onaylar; tek harf yanıtın tamamı olabilir; Escape bir ajanı durdurur. Şimdiye dönünce tuşa yeniden basın. Ctrl-C ve yapıştırma gönderilir. Siz geriye bakarken program geçmişini temizler ya da öteki ekrana geçerse görünüm o anda orada olanı gösterir ve son satırını korur: sonraki tuş yine yalnızca döner. Panel yazmayı sürdürürken satırlar yerinde kalır; panelin genişliği değişirse sarılan satırlar yerini oynatabilir. Paneldeki bir program, bir düzenleyici gibi, öteki ekranı kullanırken geçmiş yoktur ve bütün tuşlar onundur. Pek çok terminal Shift+Page Up tuşunu kendine ayırır; GNOME Terminal onu bu görünüme iletir.

Bu görünümün kullandığı öteki ekranda pek çok terminal fare tekerleğini ok tuşuna çevirir; ajan da bunu bir seçim sanabilir. Görünüm bunu kapatır (`?1007` kipi); tekerlek orada bir şey yapmaz. Görünümü saran bir pencere, program fareyi istememişken tekerleği fare bildirimi olarak verebilir: bir adım yukarı için `ESC [ < 64 ; column ; row M`, aşağı için 65. KOVAN Desktop böyle yapar. Her bildirim üç satır kaydırır. Bir program öteki ekrandayken bir şey yapmaz ve hiçbir zaman yazılmaz.

Görünüm, panelin parantezli yapıştırma kipini izler. Hem uygulama hem terminaliniz destekliyorsa yapıştırılan satırlar tek bir yapıştırma işareti çiftinin içinde gelir. Yoksa her satır sonu Enter gibi davranabilir. Bir program iki bakış arasında yapıştırma kipini değiştirirse, bir komut satırının her satırda ve `vi`'nin her iki noktada yaptığı gibi, yazılanlar yeni kiple gönderilir. Bir yapıştırma ise hiçbir zaman yapıldığı kipten başka bir kiple gönderilmez; bu, görünümü durdurur. Kipi bilmek için görünüm her böyle değişikliğin ardından bir durum sorusu (`ESC [5n`) koyar ve terminalinizin yanıttan önce gönderdiğini eski kipte yapılmış sayar. O zamana kadar Escape tuşu bekler, çünkü kesilmiş bir yapıştırma işareti aynı baytla başlar. İki saniye içinde yanıt vermeyen terminal, hiç vermeyecek sayılır. İşaretsiz metin; içindeki bir satır sonunun ardından başka metin geliyorsa, tek okumada 32'den çok harf geldiyse ya da böyle bir yapıştırmanın bir bölümünden hemen sonra satır sonu geldiyse yapıştırma sayılır. Bu yüzden sonuyla birlikte kopyalanmış tek bir kısa satır, elle yazılmış gibi görünür; yalnızca program işaret istemeye başlamışsa reddedilir.

Görünüm, `snapshot` ile aynı süreç kimliğine (PID ve başlama zamanı) bağlanır. Bu kimlik değişince ya da okunamaz olunca durur; öndeki bir iş terminali kabuğuna geri verince de. Linux'ta ve macOS'ta çalışır. `snapshot` bir süreci tanıyamıyorsa `--own-window` girdiyi reddeder.

`--follow-pane` ile görünüm, bir terminal gibi yalnızca panele ve onun ilk sürecine bağlanır. Bunu bir kabuk için kullanın: panelde programlar gelip gider, görünüm kabukla birlikte biter. **Bir ajan için kullanmayın.** Ajan bitince ona yazdığınız, arkasındaki kabuğa ulaşır ve kabuk onu çalıştırır. `snapshot --views` böyle bir görünümü, gösterdiği panelle birlikte listeler ve tuşlarını alan program hakkında bir şey söylemez: pencere, iki okuma arasında panelin `process` alanını karşılaştırır. `less` ve `vim` gibi öteki ekranı kullanan bir program varken terminal tekerleği ok tuşuna çevirir ve program kayar.

`--sight` ile görünümü saran terminal, onu birinin görüp görmediğini söyler: artık kimse görmüyorsa, örneğin öne başka bir sekme geldiyse `ESC [ 2 t`, yeniden görülüyorsa `ESC [ 1 t`. Bunlar terminallerin, simge durumuna küçültülen ve açılan pencere için kullandığı sözlerdir. Her biri tek yazmada gelirse panele ulaşmaz; yapıştırmanın içinde ise metindir. Kimse görmezken görünüm beş saniyede bir bakar, yeniden görülünce hemen. Terminali göstermeden önce ve bir tuştan önce `ESC [ 1 t` gönderin: onsuz gelen bir tuş da görünümü uyandırır, ama bu arada bir şey değiştiyse yalnızca onu gösterir ve başka bir şey yapmaz, çünkü ekranda olmayan bir şeyi yanıtlayabilirdi. Bu seçeneği yalnızca bu sözleri gönderen bir programda kullanın; elle başlattığınız terminal göndermez.

`--sight --present` ile görünüm, şimdinin görüntüsü geldiğinde bunu da söyler: her `ESC [ 1 t` için bir kez ve sırasıyla, hiçbir şey değişmemiş olsa bile `ESC ] 5682 ; present ESC \`. Başka bir bilgisayardaki görünümü gösteren bir program, bu yanıt gelene kadar tuşları tutabilir: yavaş bir hatta biri, ekranda hâlâ duran ama panelde artık olmayan bir soru için Enter'a basabilirdi. Başka baytlar kanıt değildir, çünkü yeni bir boyut eski görüntüyü yeniden çizer. Paneldeki hiçbir program bu yanıtı yazamaz: yazdıklarından yalnızca harfler ve renkler görünümden geçer.

Bu yanıtı bekleyen bir programın süre sınırı olmalıdır. Açık bir yapıştırmanın içine düşen söz metin, hattın kestiği söz ise tuş sayılır; ikisi de yanıtsız kalır. Birkaç saniye yanıt gelmezse görünümü kapatıp yenisini açın.

Görünüm hiçbir boyutu değiştirmez: terminalinizden küçük bir panel kalanını boş bırakır, büyüğünün bir bölümünü görürsünüz. `--fit` ile panel, terminalinizin her boyutu için bir kez ve başka bir görünüm değiştirdikten sonra siz yazınca yeniden, terminalinizin boyutunu alır. Bu yalnızca başka kimse bakmıyorken olur: bu pencerenin bulunduğu bir oturuma bağlı tmux istemcisi yoktur, pencerede bu panel tek başına ya da genişliğini koruyan KOVAN kenar çubuğuyla durur ve görünüm başlamadan önce ya da sonra kimse pencereye kendi boyutunu vermemiştir (`resize-window` ile olduğu gibi pencerede `window-size`). 40 sütundan ya da 10 satırdan küçük terminal hiçbir şeyi değiştirmez. Görünüm arkasında bir ayar bırakmaz: bağlanan bir sonraki istemci boyuta her zamanki gibi karar verir. Çıktığınızda panel son boyutunu korur.

Çıkmak için Ctrl-] kullanın ya da görünümü durdurmak için TERM gönderin. TERM, HUP, INT ve QUIT de içinde, çıkarken görünüm okunmamış girdiyi atar ve terminali eski haline getirir. Terminale imlecinin yerini sorar ve yanıta kadar, açık bir yapıştırmanın sonuna kadar ve bir an hiçbir şey gelmeyene kadar her şeyi atar. Bu, terminal gönderdiği sürece devam eder; ekrandaki bir satır bunu söyler. Hiç yanıt vermeyen terminalde, 2 saniye bir şey gelmeyince biter.

Bir duraklama, yapıştırmanın bittiğini kanıtlamaz; işaretsiz bir yapıştırmanın da görünümün görebileceği bir sonu yoktur. Bu yüzden görünüm, ancak yolda bir şey olmadığını kanıtlayabiliyorsa kendiliğinden çıkar:

| En son ne geldi? | Çıkarken |
| --- | --- |
| Hiçbir şey ya da yalnızca adı olan tuşlar, denetim tuşları ve fare | çıkar |
| Metin; hepsi program yapıştırma işareti isterken geldi ve terminaliniz bunları koyduğunu söyledi | çıkar |
| İşaretlerinin arasında bir yapıştırma ve sonunun ardında hiçbir şey | çıkar |
| Bu kanıt olmadan, ne kadar az olursa olsun herhangi bir metin; görünüm kendiliğinden ya da TERM ile bitse de | sorar |
| Terminal artık yanıt vermiyor | 2 saniye sonra sorar |
| Bitiş işareti gelmemiş bir yapıştırma | işareti bekler |
| `--last` ile açılmış ya da KOVAN Desktop gibi bir programın kendisi için açtığı görünümde ne gelirse gelsin | hemen çıkar: terminal onunla birlikte biter |

`--last` ile görünümü başlatan, ondan sonra terminali kimsenin okumayacağını söyler. Bunu yalnızca başlatan bilebilir: klavyeye giden yolun tamamı görünümle birlikte bitmelidir. Onu elle SSH üzerinden ya da bir çoğullayıcı panelinin ilk programı için kullanmayın; orada bir kabuk ya da komşu okumayı sürdürür. `--last` olmadan son satır, `--view` ile açılmış ve terminalinin ilk programı olan bir görünüm için geçerlidir; `SSH_CONNECTION`, `SSH_TTY`, `TMUX`, `STY` ve `ZELLIJ` değişkenlerinin hiçbiri, tuşların başka bir terminalden geldiğini söylemiyorsa.

Görünüm başlarken terminalinizden yapıştırma işareti ister ve bunları şu anda koyup koymadığını sorar (`ESC [?2004$p`). Hayır diyen ya da bu soruyu bilmeyen terminal kanıt vermez; orada görünüm her metinden sonra sorar. GNOME Terminal, tmux 3.8 ve KOVAN Desktop yanıtlar. Hiçbir soru, görünümle terminaliniz arasındaki bir programın ötesini göremez: işaretleri bilen bir çoğullayıcı, çevresindeki terminal hiç koymasa da kendi adına yanıt verir.

Son satırda sorar: `Type 4821 to leave`. Rakamlar her seferinde yenidir. Yarım saniye başka bir şey gelmedikten sonra sayılırlar, başka bir tuş onları siler. Rakamlar yazılmazsa görünüm, 30 saniye hiçbir şey gelmeyince çıkar. macOS'ta görünüm Linux'takinden daha sık sorabilir, çünkü oradaki terminal bir seferde daha az verir ve görünüm bir yapıştırmanın bittiğini her zaman anlayamaz. Bundan sonra gelen, görünümün arkasındaki programa ulaşır; bir kabuk onu satır satır çalıştırır. Metnin ardından TERM gönderen bir betik terminali kapatmalı, beklemeli ya da KILL kullanmalıdır. Büyük bir metni bu görünüme değil, programın kendi penceresine yapıştırın.

SIGKILL temizlik yapamaz. Görünüm 256 baytlık parçalarla önceden okur (süreçte en çok 16 KiB sırada bekler), ama zorla sonlandırma terminali ham kipte ve okunmamış metni çağıranın girdi kuyruğunda bırakabilir. Çıkıştan sonra gelen baytlar da çağırana gider.

Pencerede girdisi açık tam bir canlı panel bulunmalıdır; yanındaki KOVAN kenar çubuğu sayılmaz. Hem pencerede hem panelde `synchronize-panes` ayarını `off` yapın. Panele özel bir ayar, eşitlenmiş bir pencereyi geri açamaz. Pencereyi bölmek ya da eşitlemeyi açmak görünümü bitirir ve bekleyen girdiyi atar. Kopyalama kipine girmek, bağlı sürecin değişmesi ya da panelin kapanması da görünümü bitirir. Yönetilen sunucu etkileşimli erişimi yine reddeder. Yönetici erişimi, asıl soketi ve oturum adını kullanır. Bir değişiklikten sonra yeni bir PIN ile açıkça yeniden bağlanın.

## Panel seçenekleri

KOVAN panel başına durumunu tmux kullanıcı seçenekleri olarak saklar. Ajanı başlatan betikler `@kovan-agent` (algılamada kullanılan ajan adı) ve `@kovan-name` (gösterilen etiket) yazabilir. Ötekileri KOVAN yazar: `@kovan-sidebar`, `@kovan-session`, `@kovan-ending`, `@kovan-sample`, `@kovan-report`, `@kovan-task`, `@kovan-lane`, `@kovan-unsaved` (düzenin neden kaydedilmediği).

## Etkinlik ve yalnızca okunan masa

Olağan masa, kaynak sunucu başına tek kopya kilidi tutar. `desk` de `desk --monitor` da panelleri bağlanmadan listeler. Etkinlik dosyası, etkileşimli bağlanmayı önleyebilir. Her `[[machine]]` kaydı başlangıçta yalnızca izler. `input = true` ayarını yalnızca yazmak istediğiniz kişisel bir bilgisayar için yapın. Yönetilen bilgisayarlar etkileşimli bağlanmayı her zaman reddeder.

### Etkinlik dosyası

Arka plandaki bir işi bildirmek için `KOVAN_ACTIVITY_FILE` ile verilen tam yolda tek bir özel JSON nesnesi yayımlayın. Kurulu bir KOVAN onun yerine kurulum ön ekindeki (`kovan` programını tutan klasörün üstü) `lib/kovan/activity.toml` dosyasını okuyabilir; içinde ikisi de tam yol olan `socket` ve `file` metin alanları bulunur ve kuralı yalnızca eşleşen soket için geçerlidir. `KOVAN_ACTIVITY_FILE` önce gelir ve bütün soketler için geçerlidir. Sıradan bir dosya olmayan, 8 KiB'yi aşan ya da okunamayan bir `activity.toml` yine de etkinlik denetimini, veri olmadan, açar; yani güvenli tarafta kalır.

JSON dosyası en çok 64 KiB'lik sıradan bir dosya olmalı (bağlantı olamaz) ve tam üç üye içermelidir: saniye olarak Unix zamanı (`observed_at`), tmux sunucusunun tam soket yolu (`socket`) ve iş sayıları 0–40 arasında olan benzersiz oturum/pencere çiftlerinin listesi (`seats`). Oturum ve pencere adları yazdırılabilir, en çok 256 karakterdir ve tmux'taki adlarla birebir eşleşir. Aşağıdaki örneğin süresi bilerek geçmiştir.

```json
{"observed_at":1,"socket":"/example/server.sock","seats":[{"session":"studio","window":"review","jobs":1}]}
```

Bir gözlem, ancak soketi panelin sunucusuyla eşleşiyorsa, en çok 30 saniyelikse ve gelecekten değilse sayılır. Bilinmeyen üye, yinelenen çift ya da 40'ın üzerinde bir sayı dosyanın tamamını geçersiz yapar.

### Birleşik durum

- `state`; `list`, `board`, `inbox`, `wait`, Home, kenar çubuğu ve masa listesi için kanıtları birleştirir. Arka planda süren herhangi bir iş (`jobs` 0'dan büyük), boşta, belirsiz, çalışan ya da bitmiş bir paneli `working` yapar. Sizi bekleyen ve kapalı durumları önceliğini korur. Etkinlik denetimi açıkken penceresi için taze sayısı olmayan `idle` bir panel `unknown` görünür. 0 sayısı `idle` durumunu değiştirmez.
- `pane_state` terminalden okunanı korur. Nedeni için `state_source` (`pane`, `report`, `background` ya da `activity`), `state_reason` (algılama kuralı ya da `active_background_jobs`, `unmapped_worker`, `activity_unavailable`, `idle_title_without_empty_composer`), `activity_observed_at`, `job_count` ve `activity_status` (`disabled`, `fresh`, `unmapped`, `unavailable`) alanlarına bakın. Bulunmayan sayı (`null`) sıfırla aynı değildir.
- Listede olmayan bir çalışan ya da ulaşılamayan etkinlik dosyası boşta sayılmayı engeller: Flow, işi yalnızca terminal durumu da birleşik durumu da boşta olan ve etkinlik denetimi kapalı ya da sıfır işle taze olan bir panele verir. Hazır satırı eşleşmeyen bir başlık kesin değildir (`unknown`). Codex için `↓ Back to bottom` ya da `Earlier messages available` gibi görünen bir kaydırma işareti, siz en alta dönene kadar `blocked` (`codex_scrolled`) okunur. Eksik ya da eski bir etkinlik dosyası işe izin veremez.
- `roster --local --json` ayrıca adı T, sayı, tire ve kod adından oluşan kayıtsız yerel pencereleri bildirir; bunlarda `registered=false` ve `agent_ready=false` olur. `list` içindeki isteğe bağlı `codename`, böyle bir pencere adından alınan aynı gösterim etiketidir ve hiçbir yetki vermez.
- `list` ve `inbox`, açıkça seçilmedikçe o anki oturumu kullanır. `inbox --all --stale` en az dört saatlik bekleyen devirleri gösterir. Milisaniye olarak yaş ve `needs_review` işareti yalnızca bilgidir. KOVAN eski bir isteği sessizce silmez ya da kabul etmez.

### Listede

Arka planda işi olan satır `N JOB` ya da `N JOBS` etiketi gösterir (liste darsa `N◆`). Tanınan bir ajanda etiketin önündeki `◇`, geçerli bir etkinlik dosyasında penceresinin bulunmadığını; öndeki `?`, etkinlik dosyasına ulaşılamadığını; etiketin ardındaki `?` ise yazı alanının boş olduğu doğrulanmamış bir boşta başlığını gösterir. En alttaki satır, seçili işareti açıklar.

<!-- en: c534f49dda7b -->
