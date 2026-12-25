[KOVAN](../../README.tr.md) / [Belgeler](README.md) / [Komut başvurusu](cli.md) / [English](../json-api.md)

# Otomasyon için JSON arayüzleri

## Kurulumun hazır olması

`kovan doctor --json` ve `kovan check-up --json`; `schema` (1), `version`, `os`, `arch`, `ready` ve `checks` bildirir. Öğelerde `id`, `status` (pass, info, optional, fail), `message` ve `fix` bulunur. Başarısızlık 1 kodunu döndürür, JSON belgesi yine yazılır. İsteğe bağlı `--smoke`, ayrı bir tmux oturumuyla yapılan denetimi ekler. [Kurulum denetimi](cli.md#kurulum-denetimi)

Bu sayfa, KOVAN 0.9.0-alpha.10'un programlar tarafından okunan çıktılarını, `src/` içindeki yazıcıların ürettiği biçimde, alan alan sayar. Komutların yazımı ve çıkış kodları [cli.md](cli.md) sayfasındadır.

## Ortak kurallar

- **Komut başına tek belge.** Her komut tek bir JSON değeri ve ardından satır sonu yazar. Ayrıksı olanlar, satır başına bir JSON nesnesi yazan `flow watch` ve `flow serve` komutlarıdır (JSON Lines).
- **Önce çıkış koduna bakın.** `inbox`, `machines` ve `fleet`, eksik bir sonucu bütünüyle yazar ve sonra 1 ile biter. `wait --json`, 0 ve 124 için sonuç yazar, 1 için hiçbir şey yazmaz. Öteki her başarısızlık standart hataya yalnızca `kovan: MESSAGE` yazar.
- **Zamanlar**, başka türlü belirtilmedikçe Unix başlangıcından beri geçen milisaniyedir (`captured_ms`, `created`, `updated`, `at_ms`, `heartbeat_ms`, `sampled_ms`). Makine PIN'leri tmux sunucusunun başlama zamanını saniye olarak taşır; `activity_observed_at` da saniyedir.
- **Anahtar sırasının anlamı yoktur.** Bazı nesneler tanım sırasıyla, bazıları anahtara göre sıralı çıkar.
- **Kimlikler:** paneller `%N`, pencereler `@N`, oturumlar `$N`, devirler `h` + rakamlar. Adlar (oturum, bilgisayar, proje, çalışan, beceri, görev ve istek kimlikleri) şu kurala uyar: 1–48 ASCII harf, rakam, `_`, `-`; `-` ile başlayamaz.
- **Metin alanları veridir.** tmux, panel bilgilerinden C0 denetim karakterlerini çıkarır; `inbox`, `fleet`, `machines` ve `roster` öteki denetim ve yön karakterlerini de U+FFFD ile değiştirir. `list` ve `home --json` bu ikinci geçişi yapmaz. Bu alanları bir terminalde ya da sayfada göstermeden önce temizleyin.
- **`detail` tanı içindir.** Bir kural kimliği ya da kısa bir nedendir. Sözleri sürümler arasında değişebilir. Kararlarınızı `state` alanına göre verin.

## Sürümler

`kovan observe claude|codex`, en çok 2 MiB'lik tek bir JSON belgesi okur. Önizleme; `version: 1`, `provider`, `dispatch: false` ve sıralı bir `observations` dizisi döndürür. Claude satırlarında `kind`, `process`, `job` ve `attention` bulunur. Codex, `scope` ve `signal` içeren tek satır döndürür. Eksik ya da bilinmeyen alan hiçbir zaman hazır olmak anlamına gelmez. Bkz. [programların anlamları (İngilizce)](../agent-state-v2.md).

| Arayüz | Sürüm işareti | Not |
| --- | --- | --- |
| `list`, `classify`, `inbox`, `wait`, `home --json` | yok | KOVAN'ın kendi sürümü geçerlidir (`kovan --version`). |
| Devir kayıtları (`handoff`, `accept`, `cancel`, `restore`, `history`, `handoffs.json`) | yok | İsteğe bağlı `transfer` üyesi yalnızca `transfer` ile oluşturulmuş kayıtlarda bulunur. |
| `snapshot` | `version: 1` | Bir alanı ya da anlamını kaldıran değişiklik sürümü yükseltir. Bilinmeyen sürümü veri yok sayın. |
| `machines --json`, uç listesi, aktarma önerisi | `version: 1` | Uçlar, başka sürümdeki bir listeyi ya da öneriyi reddeder. |
| `flow --via` alışverişi | `version: 1` | Çağıran denetler. |
| Flow defteri | dosya adı `flow-v1.json` | İç saklama, API değildir. |

0.9.0-alpha.10 bir ön sürümdür ve aşağıdaki alanlar dondurulmuş değildir. Alpha.2; `list` çıktısına etkinlik alanlarını, gelen kutusundaki devirlere `age_ms` ve `needs_review` alanlarını, kadro satırlarına `registered`, Flow çalışanlarına `server` alanını ekledi. Bilinmeyen üyeleri yok sayan okuyucular yazın. KOVAN'ın bilgisayarlar arası iletileri daha katıdır: makineler dosyası, öneriler, alındılar ve PIN'ler bilinmeyen üyeleri reddeder; bu yüzden her uçta aynı KOVAN sürümünü çalıştırın.

## `list`

`kovan [-L|-S] [-t SESSION] list`, oturumun kenar çubuğu dışındaki her paneli için bir nesne içeren **Pane** dizisi yazar.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `id` | metin | Panel kimliği, `%N`. Yalnızca bu sunucuda ve yalnızca o yeniden başlayana kadar geçerlidir. |
| `name` | metin | Varsa `@kovan-name`, yoksa `AGENT %N`, o da yoksa `COMMAND %N` (komut yoksa `shell %N`). |
| `window` | metin | `WINDOW_INDEX WINDOW_NAME`. |
| `report` | metin ya da null | Temizlenmiş `@kovan-report` metni (`TIMESTAMP_MS/AGENT/STATE`); yoksa ya da boşsa null. Saklanan bildirim, durum üzerindeki 30 saniyelik etkisinden uzun yaşayabilir. |
| `agent` | metin ya da null | Ajanın ortak adı (`claude`, `codex`, `gemini`, …) ya da null. |
| `kind` | metin | Panelde neyin çalıştığı, sürecinden tanınır: `agent` varsa `agent`; öndeki komut bilinen bir kabuk (`bash`, `zsh`, `fish`, …) ya da bilinen bir terminal aracı veya göstergeyse (`htop`, `top`, `watch`, `less`, `vim`, `k9s`, …) `terminal`; değilse `unknown`. Terminal komutlarının listesi kapalıdır (`src/detect/mod.rs` içinde `terminal_command`): `node`, `python` ya da `ssh` gibi yorumlayıcılar ve sarmalayıcılar listede yoktur; bu yüzden bir sarmalayıcının ardındaki ajan `terminal` değil `unknown` görünür. `kind`, `state` alanından bağımsızdır: `terminal` bir panel çoğunlukla `unknown` (`terminal process`), arka plan işi varken `working`, süreci kapanınca `down` okunur. Kenar çubuğu, Home ve masadaki **TERM** etiketi daha eski ve daha geniştir: `kind` ne olursa olsun, ajanı olmayan her `unknown` paneli işaretler. |
| `state` | metin | Birleşik durum: `working`, `blocked`, `idle`, `done`, `down` ya da `unknown`. Etkinlik dosyası değiştirmediyse `pane_state` ile aynıdır. |
| `detail` | metin | Neden: `pane process exited`, `pane_report`, `local_demo`, `pane in mode`, `terminal process` (`terminal` bir panel), `unrecognized process` (ne ajan ne bilinen bir terminal komutu), `snapshot unavailable` ya da bir algılama kuralının kimliği. |
| `active` | doğru/yanlış | Etkin pencerenin etkin paneli. |
| `attention` | doğru/yanlış | Yeni bir kenar çubuğu taramasında işaretlenir: sizi bekleyen, kapalı ya da bittiğini bildiren etkin olmayan ajan. Tek bir okuma, çalışan bir kenar çubuğunun hatırladığı çalışmadan boşa geçişleri göremez. |
| `task` | metin | `@kovan-task`, yoksa boş. |
| `lane` | metin | Sabitlenmiş pano sütunu (`todo`, `doing`, `review`, `done`) ya da kendiliğinden yerleşim için boş. |
| `pane_state` | metin | Etkinlik kanıtı uygulanmadan önce terminalden okunan. |
| `codename` | metin ya da null | Pencerenin adı `T` + sayı + `-` + `NAME` ise ve `NAME` ad kuralına uyuyorsa `NAME`, değilse null. Yalnızca gösterim etiketi. |
| `job_count` | tam sayı ya da null | Taze ve geçerli bir etkinlik dosyasının bu oturum ve pencere için bildirdiği arka plan işleri. Böyle bir sayı yoksa null; bu 0 ile aynı değildir. |
| `activity_status` | metin | `disabled` (bu soket için dosya yok), `fresh` (sayı bulundu), `unmapped` (dosya geçerli, bu pencere yok), `unavailable` (denetim açık, ama dosya yok, geçersiz, eski ya da başka bir soket için). |
| `activity_observed_at` | tam sayı ya da null | Geçerli bir dosyanın `observed_at` değeri, Unix saniyesi. |
| `state_source` | metin | `pane` (ekran, süreç ya da kip), `report` (taze bir `kovan report`), `background` (0'dan çok iş) ya da `activity` (dosyanın boşta saymadığı panel). |
| `state_reason` | metin | `detail` ya da `active_background_jobs`, `unmapped_worker`, `activity_unavailable`, `idle_title_without_empty_composer`. |

Etkinlik alanları ve kuralları [cli.md](cli.md#etkinlik-ve-yalnızca-okunan-masa) sayfasındadır. Nesnenin içine düzleştirildikleri için en başta gelirler.

```json
[{"pane_state":"unknown","codename":null,"job_count":2,"activity_status":"fresh","activity_observed_at":1797376347,
  "state_source":"background","state_reason":"active_background_jobs","id":"%0","name":"cat %0","window":"0 work",
  "agent":null,"kind":"terminal","state":"working","detail":"terminal process","active":true,"task":"Write docs","lane":""}]
```

## `snapshot`

`kovan [-L|-S] snapshot [--names] [--clients] [--views] [--operator]`, tmux sunucusunun tamamı için ya da `--operator` ile kurulu iznin oturumları için tek bir nesne yazar. Yalnızca okur ve `-t SESSION` almaz.

Kökteki isteğe bağlı `host` alanı, bilgisayarların karıştırılmasını fark etmek için KOVAN'a özgü, içi okunamayan bir ipucudur. Linux'ta KOVAN, uygulamaya özgü değeri `/usr/bin/systemd-id128` programına sorar ve 32 küçük harfli onaltılık rakam döndürür. Kullanılabilir bir sağlayıcı ya da makine kimliği yoksa alan bulunmaz ve anlık görüntü yine başarılı olur. Sürüm 1 değişmez. Ne ham sistem kimliği ne de arama ayrıntıları döndürülür.

`host` yoksa o görüntü için bilgisayarı **bilinmiyor** sayın. Süre dolması ya da eksik bir yanıt, alanı bir çağrıda düşürüp sonrakinde bırakabilir. Yalnızca yokluğu, bilgisayarın değiştiği anlamına gelmez.

Yetkili bir `--operator` görüntüsü, izin tek oturumu kapsasa bile varsa aynı ipucunu içerir. İpucu tmux yeniden başlatmalarında aynı kalır. Aynı makine kimliğini taşıyan kopyalar onu paylaşır ve bir bilgisayar yanlış değer bildirebilir. Onu asla bir bağlantıyı doğrulamak ya da girdiye izin vermek için kullanmayın. SSH anahtarını ayrıca denetleyin.

`--clients` ile kökte `clients` de bulunur: `{client_pid, created_s, pin}` dizisi. Her satır; PID'si, oluşturulma zamanı (Unix saniyesi) ve etkin panel PIN'i okumadan önce ve sonra eşleşen bir tmux istemcisini anlatır. PIN, `panes` içinde de bulunmalıdır. Bağlı istemcisi olmayan sunucu boş dizi döndürür. Seçenek yoksa alan bulunmaz.

Yalnızca o sunucudaki tmux istemci sürecini eşleştirin. Yerel bir SSH süreç kimliği uzak bir istemciyi tanıtamaz. Eşleşmeyen istemcileri ve değişmiş bağlantıları atın. Odak değişince yeniden bakın ve eski örnekleri geçersiz sayın. Uçların eşleşmesi, aradaki sürede başka yere gidip dönmeyi fark edemez. Bu gözlem hiçbir zaman girdiye izin vermez.

`--follow` ile program açık kalır ve cevap verir; böylece bütün gün soran bir görünüm her okuma için yeni bir program başlatmaz. Kendiliğinden hiçbir şey yazmaz. Her nesne için standart girdisine bir satır yazın:

| Satır | Cevap |
|---|---|
| `now N` | Hemen: her şey, satır geldikten sonra okunur |
| `wait N` | En geç bir saniye sonra |

`N` satırdan satıra büyüyen bir tam sayıdır ve nesnede `request` olarak geri gelir. Yeniden sormadan önce cevabı bekleyin. Yeni bir satır eskisini geçersiz kılar: eskisi cevap almaz. Bir durumun yaşını, satırı yazdığınız andan başlayarak sayın. Program; girdisi kapanınca, 60 saniye boyunca satır gelmeyince ve KOVAN güncellenince biter. İlk sunucunun yerini başka bir sunucu aldıysa çıkış kodu 3, satır yanlışsa ya da bir okuma başarısız olursa 1'dir. O zaman yeniden başlatın.

Linux'ta ve macOS'ta `snapshot --views` ayrıca `views` döndürür: `{word_hash, created_s, pin}` dizisi. Her başlatma için 32–64 küçük harfli onaltılık karakterden yeni, rastgele bir dizi üretin ve `--view WORD` olarak `machine-join PIN --interactive` komutuna ya da onun yönetici biçimine, `--own-window` olsun olmasın, ekleyin. Bu söz aynı zamanda bir taahhüttür: görünüm, klavyeye giden yolun tamamında, onunla birlikte biten bir terminalin ilk programıdır. O zaman kendi görünümü hemen çıkar ve yolda bir yapıştırma olup olmadığını sormaz ([bağımsız klavye görünümü](cli.md#bağımsız-klavye-görünümü)). **ASCII metnin**, satır sonu olmadan, küçük harfli SHA-256 değerini karşılaştırın. Kayıt zamanı Unix saniyesidir. Eksik, belirsiz, eski ya da eşleşmeyen bağlantıları atın. İki komut için de aynı hesabı ve aynı yerel durum klasörünü kullanın.

`own_view`, bu sistemde `machine-join` komutunun kendi görünümü için aldığı seçenekleri sayar; örneğin `["--own-window","--follow-pane","--fit","--sight","--present","--last"]`; yoksa boştur. Eski bir KOVAN'da bu üye yoktur: yalnızca `--own-window` bilir. `--last` ile program, görünüm SSH üzerinden başlatılmış olsa bile ondan sonra terminali kimsenin okumayacağını söyler ([bağımsız klavye görünümü](cli.md#bağımsız-klavye-görünümü)).

İki örnekten biri defteri okuyamazsa `views` üyesinin tamamı bulunmaz, paneller yine gelir. Bu durumda klavye girdisini reddedin. Durdurulmuş bir görünüm sözünü korur ama sürene kadar listede yer almaz. Yeniden bağlandıktan sonra bir sözü asla yeniden kullanmayın.

Paylaşılan bir görünüm, pencere değişikliklerinde gerçek istemcisini izler. Bağımsız bir görünüm aynı paneli ve aynı ön süreci gerektirir. Kayıtlar iki örnekte de bulunmalıdır. Başka yere gidip dönme yine kaçabilir. Eşleşme yalnızca bir bağıntı ipucudur. Bilgisayarın kimliğini ve yönetici iznini ayrıca denetleyin, girdiden önce canlı hedefe yeniden bakın. Söz, süreç bilgilerinde görünür ve kabuk geçmişinde yer alabilir; asla parola ya da başka bir gizli bilgi kullanmayın. KOVAN yalnızca özet değerini ve sayısal bağlantı verisini, açılışa özgü bir parmak iziyle özel `views-v1.json` defterinde saklar. Bir yerel durum klasörünü en çok 256 etkin kayıt paylaşır. Sonraki bir kayıt ölüleri temizler. Anlık görüntü okumak o klasörü oluşturmaz ve değiştirmez. Linux'ta sürecin başlangıcı kanıtlanamıyorsa kayıt yapılmaz.

Her panel, panele özel ayarlar içinde olmak üzere tmux'un geçerli `synchronize-panes` seçeneğini doğru/yanlış olarak `synchronized` alanında bildirir. İki örnek arasında değer değişirse satır ve istemci bağlantıları düşer. Tek bir ajanı hedefleyen terminal; bu işaret doğruysa, eski bir üreticide yoksa ya da eskiyse girdiyi tutmalıdır. Taze bir "yanlış" bile sonraki bir tuşun yalnızca o ajana ulaşacağını garanti etmez.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `version` | tam sayı | 1. |
| `captured_ms` | tam sayı | Geçişin başlangıcı. KOVAN belgedeki hiçbir şeyi bundan önce okumadı. |
| `finished_ms` | tam sayı | Geçişin sonu. |
| `skipped` | tam sayı | Geçiş sırasında sona eren ya da kimliği değişen paneller. `panes` içinde yer almazlar: bildiğiniz bir panel yoksa onu belirsiz sayın, asla boşta saymayın. |
| `limited` | doğru/yanlış, isteğe bağlı | Yalnızca `--operator` ile ve o zaman `true`: başka oturumların panelleri ve istemcileri bulunabilir ve hiçbir yerde, `skipped` içinde de, sayılmaz. Oturumun adı geçişin başında, sonunda ve panellere ve istemcilere her bakışta değerlendirilir. Bir üyenin dayandığı bakışlardan birinde izin verilmemiş olan, `views` de içinde, orada bulunmaz. İzin, güvenilen bir istemci için süzgeçtir. tmux soketini kullanabilen birinden hiçbir şeyi gizleyemez. |
| `panes` | dizi | Kenar çubuğu dışındaki her panel için bir nesne, aşağıdaki gibi. |

| Panel alanı | Tür | Anlamı |
| --- | --- | --- |
| `pin` | Pin nesnesi | [PIN](#pin): `server`, `started`, `session`, `window`, `pane`, `pid`. Yalnız başına `%N`, sunucu yeniden başlayınca yeniden verilir. `pid` yalnızca `down` olan bir panelde 0'dır. |
| `process` | nesne ya da null | Ajanın, ajan tanınmıyorsa öndeki işin `pid` ve `started` değerleri. Panel çoğu zaman ajanlarından uzun yaşayan bir kabuk çalıştırır; art arda başlatılan iki ajan aynı PIN'i paylaşır ve burada ayrılır. `started` sistemin bir sayısıdır; Linux'ta açılıştan beri saat vuruşu, macOS'ta mikrosaniye: karşılaştırın, zaman olarak okumayın. `down` bir panelde ve yanıt kesin değilse null. |
| `captured_ms` | tam sayı | Belgenin `captured_ms` değeri; satır tek başına taşınabilsin diye yinelenir. Duvar saatidir: elinizdeki bir satırın yaşını kendi tekdüze saatinizle ölçün. |
| `evidence_ms` | tam sayı | Durumun dayandığı en eski kanıt. Ekrandan okunan durumda `captured_ms` ile aynıdır. `kovan report` ya da etkinlik dosyası en çok 30 saniye sayılır; orada bildirimin ya da dosyanın zamanıdır. `captured_ms - evidence_ms`, durumun okunduğunda ne kadar eski olduğudur. `state_source` `hook` ise, ne kadar önce olursa olsun, belirleyen olayın zamanıdır: bir saattir sessiz çalışan araç, bir saatlik kanıtla `working` görünür. Okuyan böyle bir satıra yaş sınırı koymaz: ajanın süreci yaşadıkça geçerlidir ve bunu `snapshot` denetlemiştir. |
| `session`, `window`, `name` | metin | Yalnızca `--names` ile: gösterim için etiketler; denetim ve yön karakterleri değiştirilmiştir. İnsanlar ve programlar içlerine her metni yazar. Asla anahtarın parçası değildir. `name`; `@kovan-name`, yoksa `AGENT %N` ya da `pane %N`, asla bir komut değildir. |
| `agent`, `kind`, `state`, `pane_state`, `state_source`, `state_reason`, `active` | | [`list`](#list) ile aynı. `state_source` ayrıca `hook` olabilir: ajanın kendi kancalarının kaydı belirledi. [Kurallar](live-events.md#ekran-ve-kanca-birlikte) |
| `printed_ms` | tam sayı, isteğe bağlı | Bu panelin son çıktısı; Unix milisaniyesi, tam saniye olarak. Penceredeki öteki paneller ve pencereyi seçmek onu değiştirmez. Asla `captured_ms` sonrasında değildir. İlk çıktıdan önce, son çıktı `captured_ms` sonrasında başlayan bir saniyede geldiyse (sonraki okumada vardır) ve bu zamanı bilmeyen bir tmux sunucusunda bulunmaz. |
| `signals` | dizi, isteğe bağlı | Yalnızca ajanın kancalarının kaydı varsa. Her bilgi, onu söyleyenle birlikte: `signal`, `source` (`hook` ya da `screen`), `confidence` (`direct`, `inferred` ya da `none`) ve `at_ms` (Unix milisaniyesi). Kanca ipucudur, kanıt değildir: hiçbir iş verme, birleştirme ya da onay yalnızca ona dayanamaz. |
| `work_mode` | metin | Yalnızca `state: working` ile: `list` içindeki gibi `background` ya da `waiting`. |

Bir öznenin anahtarı `pin` ile `process` alanlarının ikisidir. `process` null ise durumu bir okumadan ötekine taşımayın.

Kimlikler ekranlardan önce ve sonra okunur. Farklı çıkan panel dışarıda bırakılır; böylece bir durum, okunmadığı bir sürece asla bağlanmaz. `--names` yoksa belge bir insanın ya da programın metnini içermez. Görev başlığı, bildirim metni, komut ya da ekran satırı hiçbir zaman bulunmaz. Başarısızlıkta komut 1 ile biter ve JSON yazmaz: eski okumayı tutun ve yaşının büyümesine izin verin.

## `timeline`

`kovan [-L|-S] timeline PIN`, bir ajanın süreci başladığından beri durum değişikliklerini, [kendi kancalarının](live-events.md#ajan-şimdiye-kadar-ne-yaptı) söylediği gibi yazar. Yalnızca okur. Çıktı her zaman JSON'dur, `--json` de kabul edilir. Gitmiş ya da PIN'i farklı bir panel, JSON yazmadan 1 ile biter.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `version` | tam sayı | 1. |
| `captured_ms` | tam sayı | Okuma zamanı, Unix milisaniyesi. |
| `pin`, `process` | nesne | [`snapshot`](#snapshot) ile aynı. |
| `segments` | dizi | Zaman sırasıyla, en az bir tane. Bir bölüm, öncekinin bittiği yerde başlar. |

| Bölüm alanı | Tür | Anlamı |
| --- | --- | --- |
| `first_ms`, `last_ms` | tam sayı | Unix milisaniyesi. Kimsenin ayarlayamadığı bir saatten gelir; bu yüzden duvar saatinin değişmesi hepsini birlikte kaydırır. |
| `signal`, `primary` | metin | [`observe --timeline` (İngilizce)](../agent-state-v2.md#compare-observations-over-time) sözcükleri. `primary` şunlardan biridir: `working`, `idle`, `done`, `failed`, `interrupted`, `approval`, `waiting`, `background`, `delegated`, `monitoring`, `down` ve `unknown`. |
| `source`, `confidence` | metin | `direct` ya da `inferred` ile `hook`; kimse bir şey söylemediyse `none` ile `none`. |
| `cause` | metin, isteğe bağlı | Yalnızca `unknown` ile: `not_recorded`, `forgotten` ya da `machine_slept`. Yenileri gelebilir; bilmediğinizi nedensiz `unknown` sayın. |
| `ended_by` | metin, isteğe bağlı | Yalnızca bitmiş bir `approval` ya da `waiting` ile: `tool_ended` (izin verildi ya da bir insan olmadan reddedildi), `interrupted` (Esc ya da hayır), `new_prompt`, `turn_over`, `agent_gone` (soran alt ajan) ya da `session_over`. Aynı anda iki soru tek bölümdür; sonuncunun bitişini taşır. |
| `open` | doğru/yanlış, isteğe bağlı | Yalnızca son bölümde ve o zaman `true`: sürüyor, `last_ms` okuma zamanıdır. |

Kanca ipucudur, kanıt değildir. Hiçbir iş verme, birleştirme ya da onay yalnızca ona dayanamaz.

## `question`

`kovan [-L|-S] question PIN`, bir ajanın şu anda sorduğunu ekranından alıp yazar. Yalnızca okur ve hiçbir şeyi yanıtlamaz. Çıktı her zaman JSON'dur, `--json` de kabul edilir. **Ajanın metnini, komutları ve yolları da içerir.** PIN ve süreç, ekran okunmadan önce ve sonra karşılaştırılır; bu arada değişmiş bir panelin metni çıkmaz.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `version` | tam sayı | 1. |
| `captured_ms` | tam sayı | Okuma zamanı, Unix milisaniyesi. |
| `pin`, `process` | nesne | [`snapshot`](#snapshot) ile aynı. |
| `question` | nesne ya da null | `null`: KOVAN az önce okunan ekranda soru tanımıyor. Bu, ajanın çalıştığını ya da kimsenin bakması gerekmediğini söylemez: KOVAN'ın bilmediği bir biçim orada durabilir. |

Şimdiki ekran görülemiyorsa yanıt yoktur, JSON yazmadan 1 ile biter: panel gitmiştir ya da kopyalama kipindedir, ajan konuşmanın eski bir bölümünü gösteriyordur, ekran okunamamıştır ya da orada KOVAN'ın tanıdığı bir ajan çalışmıyordur.

| Soru alanı | Tür | Anlamı |
| --- | --- | --- |
| `hash` | metin | Sorunun sözlerini adlandırır, aşağıya bakın. |
| `kind` | metin | `permission`: komut çalıştırmak, dosya değiştirmek ya da başka bir araç kullanmak için. `choice`: ajanın kendi sorusu ya da bir plan. `start`: ilk görevden önceki soru. `unknown`: KOVAN'ın ayrıştıramadığı bir soru var; o zaman bütün metinler boş, `choices` boş ve `truncated` `true` olur. Ajanın sözleri iletişim kutusunun kendisi sanılabilecekse yanıt yine budur. |
| `title` | metin | Kutunun başlığı, sağ ucundaki tuş ipucu olmadan. Ekranda değilse soran satır. |
| `detail` | metin | Başlıkla seçenekler arasındaki öteki bütün satırlar; boşlar ve çerçeve olmadan. Bir düzenlemenin ya da planın satırları buradadır. |
| `command` | metin | Yalnızca programın kendisinin komut olarak ayırdığı. |
| `choices` | dizi | `n`: ekrandaki sayı, yoksa `null`. `label`: bu seçeneğin bütün satırları. `marked`: imleç onun üzerinde. |
| `since_ms` | tam sayı, isteğe bağlı | Ne zamandan beri açık, Unix milisaniyesi. Yalnızca ajanın kendi [kancalarından](live-events.md) ve yalnızca uyan tek bir açık soru biliyorlarsa. |
| `truncated` | doğru/yanlış | Bir şey eksik: kutu ekrandan uzun, program satır ya da seçenek atladığını söylüyor veya bir alan 8192 bayttan uzundu. |
| `altered` | doğru/yanlış | Bir şey U+FFFD ile değiştirildi: denetim karakteri, yazı yönünü değiştiren işaret ya da kimsenin görmediği bir karakter (U+00AD, U+200B, U+2060, U+FEFF, U+3164, U+2800 ve U+E0000–U+E007F etiketleri). U+200C ve U+200D birleştiricileri kalır, çünkü yazı ve emoji onlara gerek duyar. |
| `source` | metin | `screen`. |

Olmayan metin `""` olur. Satırlar satır sonuyla birleştirilir. Her satır, kutunun kenarı ve çerçevesi olmadan, ekranda durduğu gibidir. Programın kendisinin sardığı komut o satırları korur: ekranda, sarılmış bir satırı yeni bir satırdan kimse ayıramaz. Aynı nedenle bir etiketin satırlarını birleştirirken araya boşluk koymayın: program bir yolu sözcüğün ortasından bölebilir.

**Özet değer (hash) soruyu adlandırır, sorulmasını değil**: iki kez sorulan aynı komutun değeri aynıdır. Hiçbir yanıt yalnızca ona dayanamaz. `unknown` türündeki bütün sorular da tek değeri paylaşır.

`hash`; `kind`, `title`, `detail`, `command` ve ardından her `label` üzerinden alınan, küçük harfli onaltılık SHA-256'dır. Her biri, bayt uzunluğu onluk rakamlarla, `:` ve UTF-8 baytları olarak yazılır. Ayrıntısı `Do you want to proceed?`, komutu `echo ğ`, seçenekleri `Yes` ve `No` olan `Bash command` izni için bu baytlar şöyledir:

```text
10:permission12:Bash command23:Do you want to proceed?7:echo ğ3:Yes2:No
```

ve değer `eba696dfe144fe56b697e7d7be0040119c53afa70917a33dedb57c7854689e95` olur.

Ekran ajana aittir. Oraya yazdığı, bir iletişim kutusunda da olsa, iddiadır, kanıt değildir.

## `preview`

`kovan [-L NAME | -S SOCKET] [-t SESSION] preview %ID --json [--lines N]`, girdi göndermeden, odağı ya da kipi değiştirmeden ekranı ve yakın geçmişi okur. Sınır varsayılan olarak 40'tır ve 1–500 kabul eder. Bulunmayan, başka oturuma ait ve kenar çubuğu olan paneller JSON yazmadan 1 ile biter.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `version` | tam sayı | 1 |
| `pane` | metin | İstenen panel kimliği, bu sunucu ve oturum kapsamında. |
| `lines` | metin dizisi | En çok N mantıksal satır, en eskisi başta. Ekranda sarılmış satırlar birleştirilir. Sondaki boş satırlar atılır. Denetim karakterleri ve görünmeyen yön işaretleri boşlukla değiştirilir. |
| `truncated` | doğru/yanlış | Sınır yüzünden daha eski satırlar çıkarıldıysa doğru. |

```json
{"version":1,"pane":"%3","lines":["Building","Done"],"truncated":false}
```

## `home --groups FILE --json`

Gösterim sırasıyla grup dizisi:

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `group` | metin | Dosyadaki grup adı ya da gruplanmamış paneller için oturum adı. |
| `session` | metin | Oturum adı. |
| `panes` | Pane dizisi | `kind` de içinde, `list` ile aynı biçim. |
| `unavailable` | doğru/yanlış | Oturumun panelleri okunamadı. |
| `socket` | metin | Oturumun yaşadığı tmux sunucusu: `-L` adı ya da `-S` yolu. |
| `server_complete` | nesne | Yanıt veren ya da başarısız olan her sunucu için bir anahtar: üzerindeki her oturum okunduysa `true`, sunucu başarısızsa ya da bir oturuma ulaşılamadıysa `false`. Başka bir sunucu yanıt verse bile başarısız olan listelenir; çalışmayan varsayılan sunucu yazılmaz. |

`-L` ya da `-S` ile adı verilen bir sunucu yoksa ya da başarısızsa bu bir hatadır (1), asla boş dizi değildir. Varsayılan sunucularda, bir sunucu başarısızken boş sonuç da hatadır (#52).

## `classify`

`{"state": STRING, "detail": STRING}`: `state`, `down` dışında `list` ile aynı değerleri alır; `detail` kuralın kimliğidir (tanınmayan `--agent` için `unknown_agent`, hiçbir kural uymadıysa `no_match`, ajanın yazı alanında gönderilmemiş metin varsa `composer_has_text`).

Claude için `detail: "last_turn_failed"` ile `state: "unknown"`, yazı alanının bir API hatasından sonra başarısız turun soluk ipucunu gösterdiği anlamına gelir: `Send a message to try again` ya da 401 veya 403 gibi bir redden sonra `Once fixed, send a message`. Alanın hemen üstündeki boş satırlar ve sağa dayalı tek bir bildirim onu hatadan ayırabilir. Yeni bir yanıt, istek ya da ayırıcı eşleşmeyi bozar. İlk harfin üzerindeki ters renkli imlece izin verilir. Biçim yoksa aynı metin yine taslak sayılır.

### Öndeki ve arka plandaki iş

`list` ve makine satırlarındaki isteğe bağlı `work_mode`, `state: "working"` durumunu inceltir. Masalar ve pano, yalnızca arka plan işi görünüyorsa **ARKA PLAN**, ajan arka plandaki ajanları açıkça bekliyorsa **ASKIDA** gösterir. Önde süren bir tur, arka plan işleriyle birlikte bulunabilir. Yalnızca iş sayısı; süren bir turu, bitişi ya da uygun olmayı kanıtlayamaz. Bu alanı olmayan eski uçlar ilk durumu korur. Dağıtım ve var olan `--until working` koşulu yine temkinli durumu kullanır. Açıkça istenen `--until background,waiting`, uyan kipi `wait.state` içinde döndürür. Bulunmayan kip, süren bir tur için kanıt değildir.

## `inbox --json`

Tek bir **Report** nesnesi.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `captured_ms` | tam sayı | Okuma zamanı. |
| `scope` | metin | `session` ya da `all`. |
| `sessions` | `{id, name}` dizisi | Okunan oturumlar; ada, sonra kimliğe göre sıralı. |
| `items` | Item dizisi | Önce sizi bekleyen, sonra kapalı paneller, devirler, ardından biten, başarısız turlar ve gönderilmemiş yazı. Her grup içinde oturuma ve kimliğe göre. |
| `errors` | metin dizisi | İnsanın okuyacağı okuma hataları. |
| `complete` | doğru/yanlış | `errors` boş. Yanlışsa komut 1 ile biter. |
| `working`, `idle`, `unknown` | tam sayı | Sayılan ama listelenmeyen paneller. |

**Item**; `state`, `session`, `id`, `task` ve ayırıcı bir `kind` içerir:

| `kind` | `state` | Ek alanlar |
| --- | --- | --- |
| `pane` | `blocked`, `down`, `done`, `turn failed` (Claude'un yeniden deneme ipucu) ya da `unsent input` (taslak). Son ikisi `done` ile sıralanır. | `window` (metin), `name` (metin), `active` (doğru/yanlış) |
| `handoff` | `pending` (açık devir), `assigning` (yarım uygulanmış: kayıt durduğunda hedefe yazılıyordu), `expired` ya da `orphaned`; `assigning`, `expired` ve `orphaned` her zaman `needs_review` koyar | `age_ms` (tam sayı, `captured_ms` eksi oluşturulma zamanı), `needs_review` (doğru/yanlış, dört saat ve sonrasında doğru), `stage`, `from`, `to`. Bilgisayarlar arası kayıtta `from` ve `to`, `MACHINE/%N` olarak yazılır. |

Devir öğesinde `id` defterdeki kimlik, `session` oturum adıdır. Notlar ve `detail` hiçbir zaman yer almaz. `--stale` ile `items` yalnızca `needs_review: true` olan devirleri tutar; sayılar ve `complete` değişmez. `needs_review` bilgi içindir ve bir isteği asla kapatmaz.

```json
{"captured_ms":1797375551982,"scope":"session","sessions":[{"id":"$0","name":"docs"}],
 "items":[{"state":"pending","session":"docs","id":"h1797375551939000001","task":"Write the CLI reference",
           "kind":"handoff","age_ms":43,"needs_review":false,"stage":"verify","from":"%0","to":"%2"}],
 "errors":[],"complete":true,"working":0,"idle":0,"unknown":3}
```

`fleet` için eksiksiz raporu `kovan inbox --all --json` ile dışa aktarın. Okuyucu, yukarıdaki tablodaki sekiz öğe durumunun hepsini kabul eder. Bilinmeyen durumları ve `inbox --stale --json` gibi süzülmüş çıktıları reddeder. Eksik bir rapor yine okunur ve `INCOMPLETE` görünür.

Zorunlu alanlar `captured_ms` (sıfır olmayan), `complete`, `working`, `idle`, `unknown` ve `items[].{session, id, state, task}`. Varsa Fleet; panel adını ya da devrin uçlarını, aşamayı, yaşı ve inceleme işaretini gösterir. Sahipsiz devirlerde `server gone` ve `session gone` nedenlerini tanır.

## `wait --json`

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `id` | metin | Verilen panel. |
| `state` | metin | Son gözlenen durum (hiçbir şey sınıflandırılmadıysa `unknown`). |
| `detail` | metin | Panelin neden o durumda olduğu; örneğin okunamadığında `snapshot unavailable`. Hiçbir şey sınıflandırılmadıysa boş. Okunamayan ekran asla eşleşmez. |
| `matched` | doğru/yanlış | İstenen bir durum görüldü ve doğrulandı. Kod 0. |
| `timed_out` | doğru/yanlış | Her zaman `!matched`. Kod 124. |
| `elapsed_ms` | tam sayı | Komut başladığından beri geçen süre. |

## Devir kaydı

`handoff`, `accept`, `cancel` ve `restore` (tek nesne) ile `history` (dizi) yazar; `handoffs.json` içinde dizi olarak saklanır.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `id` | metin | `h` + oluşturulma milisaniyesi + 6 haneli sıra. |
| `session` | metin | Kayıt oluşturulduğundaki oturum adı. `history -t` buna göre süzer. |
| `from`, `to` | metin | Gönderen ve alıcı panel kimlikleri (`%N`); aktarmalarda alıcı bilgisayardakiler. |
| `task` | metin | Yazılacak başlık, 1–120 karakter. |
| `note` | metin | Not, 1–1000 karakter. **Özeldir:** `inbox` ve `fleet` çıktısında yer almaz. |
| `stage` | metin | `discover`, `build`, `verify` ya da `decide`. |
| `state` | metin | `pending`, `assigning`, `accepted`, `cancelled` ya da `restored`. Bkz. [devir durumları (İngilizce)](../architecture.md#handoff-states). |
| `created`, `updated` | tam sayı | Milisaniye. |
| `target` | nesne | Alıcının bağlantısı: `server` (tmux sunucusunun `"PID:START_TIME"` değeri), `session_id` (`$N`), `window` (`@N`), `pid` (alıcı panelin süreci). |
| `parent` | metin ya da null | Bir `restore` için kaynak kayıt. |
| `transfer` | Proposal, isteğe bağlı | Yalnızca `machine-receive` ile oluşturulmuş kayıtlarda. |

```json
{"id":"h1797375551939000001","session":"docs","from":"%0","to":"%2","task":"Write the CLI reference",
 "note":"Check flags","stage":"verify","state":"accepted","created":1797375551939,"updated":1797375558017,
 "target":{"server":"519760:1797375546","session_id":"$0","window":"@0","pid":521171},"parent":null}
```

## Makineler

### Pin

Bir panel, bilgisayarlar arasında bir **Pin** ile adreslenir; nesne olarak ya da `SERVER.STARTED.SESSION.WINDOW.PANE.PID` biçiminde yazılır (onluk, başta sıfır yok; yazım birebir geri dönmelidir).

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `server` | tam sayı | tmux sunucusunun PID'si (sıfır olmayan). |
| `started` | tam sayı | tmux sunucusunun başlama zamanı, Unix saniyesi (sıfır olmayan). |
| `session`, `window`, `pane` | tam sayı | `$N`, `@N`, `%N` kimliklerinin sayı bölümü. |
| `pid` | tam sayı | Panelin süreç kimliği. |

### `machines FILE --json`

`{"version": 1, "complete": BOOL, "machines": [Status...]}`. Herhangi bir bilgisayar çevrimdışıysa `complete` yanlıştır ve komut 1 ile biter.

**Status**:

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `machine` | metin | Ayarlanmış ad. |
| `mode` | metin | Masa ayarı girdiye izin veriyorsa (`input = true`) `interactive`, değilse `monitor`. Bağlantıdan bağımsızdır. |
| `online` | doğru/yanlış | Liste isteği başarılı oldu mu. |
| `panes` | Row dizisi | Çevrimdışıyken boş. |

**Row**:

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `session` | metin | Oturum adı. |
| `name` | metin | `list` içindeki gibi panel etiketi. |
| `state` | metin | `list` durumları, ayrıca tanınmayan süreç için `shell`. |
| `task` | metin | Görev başlığı ya da boş. |
| `pin` | Pin | Panelin kimliği. |
| `active` | doğru/yanlış | Penceresinin etkin paneli. |
| `available` | doğru/yanlış | Canlı, kopyalama kipinde değil, PID'si var. |
| `target` | metin | `MACHINE/ENCODED_PIN`; `transfer` komutunun beklediği değer. Ham uç listesinde yer almaz. |

Ham uç listesi (`kovan -L SERVER machine-inventory`), `target` olmadan `{"version": 1, "panes": [Row...]}` biçimindedir ve o sunucudaki bütün oturumları kapsar.

### `machines FILE --config --json`

Dosyadaki sırayla `{"version": 1, "machines": [Entry...]}`. Kimseyle bağlantı kurulmaz; bu yüzden buradaki hiçbir şey bir bilgisayara ulaşılabildiğini söylemez. `machines FILE` komutunun reddettiği dosya burada da aynı iletiyle, 1 koduyla ve JSON yazılmadan reddedilir.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `name` | metin | Dosyada, büyük-küçük harf ayrımı olmadan benzersiz. Kullanıcının seçtiği bir addır, bilgisayarın kanıtı değildir. |
| `colony` | metin, isteğe bağlı | `ours` ya da `outside`. Yalnızca gösterim için. |
| `ssh` | dizi, isteğe bağlı | Dosyadaki sırayla yollar. KOVAN'ın masası en son çalışandan başlar. Yoksa: bu bilgisayar. |
| `program` | metin, isteğe bağlı | Yalnızca `ssh` ile: orada çalıştırılacak program; dosyada yoksa `kovan`. |
| `server` ya da `socket` | metin | İkisinden tam biri: `-L` için ad, dosyada yoksa `kovan`; ya da `-S` için yol. |
| `input`, `operator` | doğru/yanlış | Dosyada yoksa `false`. Bu istemcinin istemesine izin verirler. Kararı uç verir. |

`KOVAN_SSH_CONFIG` verilmişse KOVAN onu `ssh -F` ile iletir. Dosyanın parçası değildir ve bu belgede bulunmaz.

### `transfer`

Çağıran, alıcının standart girdisine bir **Proposal** gönderir ve geri aldığı **Receipt** nesnesini yazar.

Proposal: `version` (1), `request` (istek kimliği), `origin` ve `destination` (farklı bilgisayar adları), `from` ve `to` (yazılmış PIN'ler), `title` (kaynak görev, 1–120 yazdırılabilir karakter, `;` ile bitmeyen), `note` (1–1000), `stage`.

Receipt (`transfer` komutunun standart çıktısı):

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `request` | metin | Gönderilen istek kimliği. |
| `id` | metin | Alıcının defterindeki devir kimliği. |
| `to` | metin | Alıcının yazılmış PIN'i. |
| `state` | metin | O devir kaydının durumu (yeni öneri için `pending`). |

Red ya da eksik veya uyuşmayan alındı, `transfer` komutunu JSON yazmadan 1 ile bitirir. Alıcı `refused CODE` yazar: `conflict` (aynı kimlik başka içerikle kullanılmış: o kimlikle yeniden denemeyin), `busy` (alıcıya zaten iş verilmiş ya da kullanımda: aynı komutu sonra yeniden deneyin), `unavailable` (hedef panel yok ya da artık PIN'ine uymuyor: başka bir hedef seçin). 0.9.0-alpha.3'ten eski bir alıcı yalın `refused` yazar; yeni çağıran bunu `refused` kodu olarak okur. Yeni bir alıcıdan `refused CODE` alan eski çağıran, "reddedildi" yerine JSON ayrıştırma hatası bildirir ve yine alındı kabul etmez; bu yüzden iki ucu birlikte güncelleyin.

### `roster --json`

`mesh-list --json` çıktısından okunan koltukların dizisi. O komut; beş alanın hepsini içeren bir JSON nesneleri akışı (bitişik ya da satır satır) üretmelidir: `codename`, `role`, `terminal_backend` (temizlenmiş metinler), `agent_ready`, `alive` (doğru/yanlış).

`--local` ile her kadro satırında ayrıca `registered: true` bulunur ve kayıtsız yerel pencereler `{"codename", "role": "local-only", "registered": false, "agent_ready": false, "terminal_backend": "tmux", "alive": false, "pane_present": true, "session"}` olarak ardından gelir.

## Flow

`desk` dışındaki bütün Flow eylemleri JSON yazar. Alan değerleri denetlenmiş metindir.

**Worker** (`enroll`, `pause`, `resume`): `project`, `name`, `skill`, `pin` (Pin nesnesi), `enabled` (doğru/yanlış).

**Job** (`submit`, `retry`, `show`, `read` ve her iş eylemi):

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `project`, `id` | metin | Proje ve görev kimliği. |
| `origin` | metin | İşi verenin etiketi. |
| `skill`, `title` | metin | Yönlendirme becerisi ve başlık. |
| `worker` | metin | Atanan çalışan, beklerken boş. |
| `pin` | Pin ya da null | Atamada bağlanan çalışan paneli. |
| `attempt` | tam sayı | Yeni görevde 1, her yeniden denemede +1. |
| `previous` | metin ya da null | Yeniden denenen görevin kimliği. |
| `state` | metin | `waiting`, `recorded`, `seen`, `accepted`, `running`, `needs_input`, `uncertain`, `cancelling`, `cancelled`, `declined`, `result`, `verified`. |
| `events` | Event dizisi | Konuşma, en eskisi başta. |
| `read` | nesne | Alıcı adı → okundu sayılan en yüksek `seq`. |
| `heartbeat_ms` | tam sayı | Son yaşam işareti, kabulden önce 0. |
| `outcome` | metin | `ok`, `failed`, `partial` ya da boş. |
| `summary`, `evidence` | metin | `result` içinden. |
| `subject` | metin ya da null | Sonucun hangi iş sürümü için olduğu; sonuçtan hemen sonraki `subject` olayından okunur. Null: kimse söylemedi ya da konuşma kendisiyle çelişiyor. |
| `review` | metin | `verified` olana kadar `none`. Sonra, inceleme aynı sürümü söylüyorsa `subject`, değilse `no version given`. |

**Event**: `seq` (1'den başlar, aralıksız), `at_ms`, `kind` (`submitted`, `recorded`, `seen`, `accepted`, `decline`, `started`, `question`, `answer`, `cancel`, `stopped`, `result`, `late_result`, `subject`, `verified`, `stalled`), `actor` (etiket ya da `system`), `to` (alıcının etiketi; `submitted` ve `subject` için ya da henüz çalışan atanmadıysa boş), `body` (`recorded` için başlık, `question` ve `answer` için metin, `result` ve `late_result` için özet, `subject` için söz, `verified` için o söz ya da `no version given`, `stalled` için `No current heartbeat`, değilse boş). Her türün ardındaki geçişler [architecture.md (İngilizce)](../architecture.md#flow-ledger) sayfasındadır.

**Report** (`status`, `tick`):

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `project` | metin | Proje. |
| `workers[]` | nesne | `name`, `server` (bağlı panelin tmux sunucu PID'si), `pane` (`%N`), `skill`, `enabled`, `source` (panelin `state_source` değeri: `pane`, `report`, `background`, `activity` ya da `disconnected`), `sampled_ms`, `age_ms`, `stale` (canlı gözlem yok ya da 5 saniyeden eski), `eligible` (şu anda iş alırdı), `state` (Row durumu ya da `offline`), `unread` (tam sayı). |
| `jobs[]` | nesne | `id`, `title`, `worker`, `attempt`, `state`, `overdue` (süresi geçti, `tick` henüz çalışmadı), `origin`, `skill`, `outcome`, `server` (sayı ya da null: iş atandığında kaydedilen tmux sunucu PID'si; atamadan önce null). Metin görünümü bunu SERVER sütununda, bilinmiyorsa `-` olarak yazar. |
| `waiting[]` | nesne | Birinin bir şey yapması gereken görevler, en eskisi başta: `id`, `title`, `skill`, `role` (`worker`, `origin` ya da `reviewer`), `name` (metin ya da null: beceriye sahip herhangi bir çalışan ya da herhangi bir denetleyen), `since_ms` (Unix milisaniyesi), `for_ms`. Süren iş ve kapanmış görevler burada yer almaz. |

**Mail** (`mail NAME`): `{"unread": N, "quiet": BOOL, "quiet_window": [FROM, TO] | null, "items": [{id, attempt, title, event, state}]}`.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `quiet` | doğru/yanlış | `NAME` şu anki UTC saatinde susturulmuş mu. |
| `quiet_window` | dizi ya da null | Ayarlanmış UTC saatleri; başlangıç dahil, bitiş hariç. `[22, 7]` gece yarısını aşar. Ayarlanmamış ya da kaldırılmışsa (`quiet NAME 0 0`) `null` döner. Okumak bu aralığı değiştirmez. |

`watch` ve `serve`, susturulmamışken her yeni öğeyi bir kez, kendi satırında yazar.

Öteki yanıtlar: `quiet` → `[FROM, TO]`; `jump` → `{"pane": "%N"}`.

**Uzak alışveriş** (`flow --via`): istek, `machine-flow` komutunun standart girdisindeki `[PROJECT, ACTION, ARGS...]` JSON dizisidir (16 KiB'den küçük). Yanıt `{"version": 1, "request": [same array], "reply": VALUE}` ya da `{"version": 1, "request": [...], "refused": ERROR_KIND}` olur. Düzenleyici nedeni biliyorsa `ERROR_KIND`; `conflict` (değiştirmeden yeniden denemeyin), `busy` (aynı komutu yeniden deneyin), `unavailable` (önce panele bakın) ya da `repeated` (bu kişi bu adımı zaten kaydetti), değilse genel bir hata türüdür; iletinin kendisi asla değildir.

## KOVAN'ın yazdığı dosyalar

İki dosya da `$XDG_STATE_HOME/kovan/` ya da `~/.local/state/kovan/` altında özeldir (klasör 0700, dosyalar 0600). Biçimleri yukarıdaki kayıtlara uyar. Her yazma dosyayı tek adımda değiştirir; yine de içeriği de denetleyen `history` ve `flow ... show` komutlarını yeğleyin. Ayrıntılar [architecture.md (İngilizce)](../architecture.md#data-and-journals) sayfasındadır.

## `review --json`

`kovan review [--staged | --pr NUMBER [--repo OWNER/REPO]] --json`, inceleme ekranını açmadan tek bir belge yazar. Değişiklikler, metin görünümüyle aynı Git ya da GitHub komutundan gelir. Fark yoksa `files` dizisi boştur.

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `version` | tam sayı | 1 |
| `source` | nesne | `kind`; `unstaged`, `staged` ya da `pr`. `pr`, istek numarası ya da null. `repo`, açıkça verilen sahip/depo ya da null. |
| `new_files` | nesne ya da null | Yalnız `unstaged` için: Git'in henüz tanımadığı ve yok saymadığı dosyalar. `names` en çok 200 ad taşır, `more` dışarıda kalanların sayısıdır. `null`, listelenemediklerini söyler; "hiç yok" demek değildir. İçlerindekiler hiçbir zaman verilmez. |
| `files` | dizi | Her dosyada `path`, `old_path` (ad değiştiyse önceki ad, değilse null), `status` (`modified`, `added`, `deleted` ya da `renamed`), `binary` (doğru/yanlış) ve `hunks`. |
| `hunks` | dizi | Her parçada birleşik fark `header` satırı ve sıralı `lines`. İkili dosyalarda ve yalnızca ad değişikliğinde parça yoktur. |
| `lines` | dizi | Her satırda `kind` (`context`, `add` ya da `del`) ve baştaki işaret olmadan `text`. Git'in eksik son satır sonu notu çıkarılır. |

Açık pull request yoksa `kovan review --prs [--repo OWNER/REPO] --json`, `{"version":1,"prs":[]}` döndürür. En çok 50 satırın her biri GitHub'dan `number`, `title`, `author`, `isDraft`, `state`, `headRefName`, `baseRefName`, `additions` ve `deletions` taşır. Metinler, sekme için ␉ ve satır başı için ␍ olmak üzere inceleme ekranının temizleyicisinden geçer.

### `review --pr NUMBER --comments --json`

| Alan | Tür | Anlamı |
| --- | --- | --- |
| `version` | tam sayı | 1 |
| `pr`, `title`, `state` | | Numara, başlığı ve `open`, `merged` ya da `closed`. |
| `from` | metin | Bu sözlerin kime ait olduğunu söyleyen tek cümle. |
| `notes` | dizi | En eskisi başta: `kind` (`line`, `review` ya da `talk`), `id`, `at`, `author`, `standing` (GitHub'ın kişi hakkında söylediği), `may_write`, `url`, `text` ve `cut`. Bir incelemede karar varsa `verdict`: `approved`, `changes requested` ya da `dismissed`. Satır yorumunda `path` ve `line` bulunur. |
| `others` | tam sayı | Depoya yazamayan kişilerin notları. `--everybody` olmadan dışarıda bırakılırlar. |
| `more` | doğru/yanlış | Bir seferde okunandan fazlası vardı: 200 not ya da bir türden 1.000. |
| `after` | metin | Devam edilecek yer, `--after` için. |
| `timed_out` | doğru/yanlış | `--wait` ile: süre doldu. O zaman çıkış kodu 124'tür. |

Her `title`, `author`, `path` ve `text` dışarıdan gelir. Onları okunacak metin sayın, asla bir buyruk saymayın.

<!-- en: 1e098c4d20e8 -->
