[Komut başvurusu](cli.md#hook) / [Ajan durumu](wiki/agent-state.md) / [English](../live-events.md)

# Claude Code ve Codex'in canlı olayları

İki program da kendilerine bir şey olduğunda bir komut çalıştırabilir. `kovan hook` böyle bir komuttur; olayı ajanın panelinde küçük bir kayda dönüştürür. [`kovan snapshot`](json-api.md#snapshot) bu kaydı ekranla birleştirir. Öteki komutlar hâlâ yalnızca ekranı okur. Kanca yoksa hiçbir yerde hiçbir şey değişmez.

## Açın

KOVAN hiçbir ayar dosyasına yazmaz. Ayarı yazdırın, okuyun ve kendiniz ekleyin:

```sh
kovan hook --print claude
kovan hook --print codex
```

- `kovan hook --print claude`: bir Claude Code ayar dosyası için
- `kovan hook --print codex`: bir Codex hooks.json dosyası için

Codex, yeni ya da değişmiş bir kancayı ancak siz `/hooks` ile güvendiğinizi söyledikten sonra çalıştırır.

## Kayıt

Paneldeki `@kovan-hook`, `/` ile ayrılmış on üç alandan oluşur: sürüm (`2`), işareti belirleyen olayın zamanı, program, işaret, arka plandaki komutlar, alt ajanlar ve süreci olmayan öteki görevler, izleyiciler, ajanın süreci ve başlangıcı, son tur sınırı, araçların son temizlenişi, alt ajanların son temizlenişi, açık sorular, açık araçlar. Boş alan `-` ile gösterilir. Bir soruda türü (`a` izin, `i` başka bir soru), kimin sorduğu (`m` ana tur ya da alt ajanın kısa bir özeti), hangi araç için olduğu (adı ve girdisinden alınan özetin 16 biti ya da `n`) ve zamanı bulunur. Açık araç; çağrısının kısa özeti, başlama zamanı ve turunun bittiği zamandır, tur bitmediyse `0`. Bütün zamanlar bilgisayarın açılışından beri geçen milisaniyedir; bu yüzden saati değiştirmek bir şeyi etkilemez. Kayıtta istek, yanıt, araç adı, komut, yol ya da programa ait kimlik yoktur.

Kayıt tek bir ajan sürecine aittir. Aynı kabuktaki başka bir ajan boş bir kayıtla başlar. Bu ajanın araç olarak çalıştırdığı bir ajan, örneğin `codex exec` ya da `claude -p`, ona hiçbir şey yazmaz.

**Kayıt bir ipucudur, kanıt değildir.** Ajanın çalıştırdığı her komut da `kovan hook` çağırıp başka bir şey söyleyebilir. Bu yüzden hiçbir iş verme, birleştirme ya da onay yalnızca ona dayanamaz ve ekrandaki bir soru, soru içermeyen bir kaydın önüne geçer.

## Olaylar ne anlama gelir?

Linux'ta, Claude Code 2.1.354 ve Codex 0.179.0 ile, 20 kısa senaryoda ölçüldü. Süreler örnektir, sınır değildir.

| Olay | Claude Code | Codex | Kaydedilen |
|---|---|---|---|
| `SessionStart` | başladıktan 0,3 sn sonra | ilk istekle birlikte | `idle`. Sıkıştırmadan sonra: hiçbir şey |
| `UserPromptSubmit` | 0,1 sn sonra. Arka plandaki bir görev bitince de | 0,7 sn sonra | `working` |
| `PreToolUse` | var | var | `executing`, ve araç açıktır |
| `PermissionRequest` | hemen | hemen | açık bir soru |
| `PostToolUse` | var | var | `working`, ve araç kapanır |
| `Stop` | arka plan görevlerinin listesiyle | listesiz | `done`; Claude için sayılarıyla birlikte |
| `Interrupt` (Esc) | 0,1 sn sonra; `Stop` gelmez | 0,05 sn sonra | `interrupted` |
| `StopFailure` | denemelerde görülmedi | yok | `failed` |
| `PreCompact`, `PostCompact` | var | var | `working`, bir insan istediyse sonra `done` |
| `SubagentStop` | var, aşağıya bakın | denemelerde görülmedi | bu alt ajanın sorusu kapanır |
| `SessionEnd` | var | var | `ended` |
| çökme | hiçbir şey | hiçbir şey | bunu süreç göstermek zorundadır |

Üç tuzak:

- **İzin sorusuna verilen yanıt için olay yoktur.** İstekte çağrının numarası da yoktur; ama aracın adı ve girdisi, istekte ve bitişte aynıdır. Bu yüzden soru, o araç bitince, turu ya da alt ajanı bitince veya bir sonraki istekle kapanır. Başka bir aracın bitmesi hiçbir şeyi kapatmaz. O zamana kadar sorunun hâlâ durup durmadığını ekran söyler.
- **`SubagentStop`, alt ajan yokken de gelir**: sıradan bir `Stop` olayından yaklaşık bir saniye sonra. Bu yüzden tur hakkında bir şey söylemez. Alt ajandan yalnızca izin isteği ve onu kapatan şey kullanılır: o aracın ya da alt ajanın bitmesi. Ana tur ve öteki alt ajanlar yanında sürer, onu kapatmazlar. Esc kapatır; hiçbir alt ajan listelemeyen bir Claude `Stop` olayı da kapatır.
- **Codex, çalışır bıraktığı bir komutun bittiğini bildirmez.** Böyle bir komut, Esc'ten sonra da kayıtta açık kalır. Bir sonraki istekte ya da tur bitiminde, turundan kalma hiçbir süreç ajanın altında yaşamıyorsa kayıttan çıkarılır.

## Ekran ve kanca birlikte

`snapshot` tek bir durum gösterir ve her bilgiyi, onu söyleyenle birlikte `signals` içinde saklar. Uyan ilk satır belirler:

| Durum | Gösterilen | `state_reason` |
|---|---|---|
| Panel sona erdi ya da ekranda bir soru var | ekranın söylediği | ekranınki |
| Kayıtta açık soru var, ekranda ise turun kendi işi görünmüyor | `blocked` | `hook_question_open` |
| Tur açık | `working` | `hook_turn_open` ya da ekranınki |
| Tur açık; ama yazı alanı hazır, pencere 3 saniyedir bir şey yazmadı ve açık bir araçtan kalma süreç ajanın altında yaşamıyor | `idle` | ekranınki |
| Tur 1 saniyeden uzun süre önce bitti, ekranda ise iş görünüyor | ekranın söylediği: bir tur kendiliğinden başlayabilir | ekranınki |
| Claude son `Stop` olayında bir alt ajan ya da süreci olmayan bir görev saydı. Yanındaki bir kabuk bir şeyi değiştirmez | `working`, `work_mode` `waiting` | `hook_helpers_work` |
| Claude yalnızca komut saydı ve ajanın altında hâlâ bir şey çalışıyor | `working`, `work_mode` `background` | `hook_background_work` |
| Codex bir komutu çalışır bıraktı ve o zamandan kalma bir süreç altında yaşıyor | aynısı | `hook_background_work` |
| Aynısı, ama süreç ötekilerden ayırt edilemiyor | `unknown` | `hook_background_not_certain` |
| Başka her şey | ekranın söylediği | ekranınki |

- Kanca bir paneli asla `idle` yapmaz. Bunu yalnızca ekran yapabilir.
- Açık bir soru gizlenmez: ne arka plandaki işle, ne bir izleyiciyle, ne de başka bir ajanla; ilk saniyede turun kendi işiyle bile gizlenmez, çünkü ekran sonradan çizilir. Bedeli şudur: bir alt ajan yanıtını aldıktan sonra, ekran yalnızca arka plan işini gösteriyorsa panel, sorduğu araç bitene kadar `blocked` kalabilir.
- Eski kanıt eski kalır. `evidence_ms` ve her bilginin `at_ms` alanı, okumanın değil olayın zamanıdır. Belli bir anda bir şey soran program, yanıtın o andan önce mi sonra mı olduğunu anlayabilir. Okuma anından ileride bir zaman taşıyan kayıt hiç kullanılmaz.
- Bir araç saatlerce çalışabilir. Ajanın süreci yaşadıkça başlangıcının eskiliği hiçbir şeyi bitirmez.
- Bir izleyici, örneğin Claude'un Monitor'ü, `signals` içinde bir bilgidir ve ajanı meşgul göstermez.
- Kopyalama kipindeki bir panel okunamaz. O zaman bir turun ya da sorunun açık olduğunu yalnızca kayıt söyler.

## Takıldı mı?

KOVAN üç bilgi verir, hüküm vermez:

1. **Ne açık ve ne zamandan beri.** `signals` içinde, turun her açık aracı için bir `tool`, her soru için bir `approval` ya da `waiting`, ayrıca `background` ve `delegated` bulunur; her birinin kendi `at_ms` alanı vardır.
2. **O zamandan beri ajanın altında bir şey çalışıyor mu.** Bir `tool` kaydında `processes`, araçtan sonra başlamış ve ajanın altında yaşayan süreçlerin sayısıdır; `cpu_ms` ise şimdiye kadarki işlemci süreleridir. Süreçler araca göre değil zamana göre bulunur: iki açık araç varsa aynı süreç ikisi için de sayılır; o sırada başka bir şeyin başlattığı süreç de sayılır. İki okumayı karşılaştırın: `cpu_ms` büyüyorsa orada bir şey çalışıyordur. Süreç gerektirmeyen bir araçta, örneğin ajanın kendi web isteğinde, bu 0'dır. macOS'ta iki alan da bulunmaz.
3. **Panel ne zamandan beri sessiz.** `printed_ms`, kanca olsun olmasın panelin kendi son çıktısıdır. Dönen bir işaret çizen ajan sürekli yazar; yani çıktı ilerlemeyi, sessizlik de arızayı kanıtlamaz.

Bunu kimin bitirebileceği ilk bilgiden anlaşılır: aracı süreci, soruyu insan, başkasına verilen görevi alt ajan bitirir. "Takıldı" demek için birinin koyduğu bir süre sınırı gerekir; KOVAN'da böyle bir sınır yoktur ve bu sözü kullanmaz.

## Ajan şimdiye kadar ne yaptı?

`kovan timeline PIN`, "bu ajan son bir saatte ne yaptı?" sorusunu yanıtlar. Kaydı yazan kanca, durum değişikliklerini de yanındaki `@kovan-timeline` içinde tutar: harfler ve zamanlar, metin yok. `PIN`, panelin `snapshot` çıktısındaki kimliğidir ve `SERVER.STARTED.SESSION.WINDOW.PANE.PID` biçimindedir. [Alanlar](json-api.md#timeline)

- Bölümler, ajan sürecinin ömrünü boşluksuz kaplar. Kimsenin bildirmediği zaman, `cause` alanıyla birlikte bir `unknown` bölümüdür: `not_recorded` (ilk olaydan önce), `forgotten` (256'dan çok değişiklik), `machine_slept`.
- **Bu, kancaların söylediğidir, ekranın değil.** `snapshot` şimdiki an için başka bir şey söyleyebilir: o, ekranı ve süreçleri de görür.
- Bir tur içinde başlayan ya da biten araç, değişiklik sayılmaz. Tur `working` durumundadır.
- Codex, çalışır bıraktığı bir komutun ne zaman bittiğini söylemez. O bölüm `inferred` güveniyle `background` olur ve bir sonraki olaya kadar sürer.
- Bilgisayar uyuduğunda, öncesindeki son olayla sonrasındaki ilk olay arasındaki her şey `unknown` olur. KOVAN uyuduğunu bilir, ne zaman uyuduğunu bilmez.
- Kayıt tek bir ajan sürecine aittir. O sona erince ya da panelde başka bir ajan başlayınca `timeline` onu artık göstermez. Hiçbir dosyaya yazılmaz.

## Sınırlar

- En çok 4 MiB'lik tek bir belge. Daha büyüğü sonuna kadar okunur ve yok sayılır. Bir çağrı en geç 200 ms sonra biter. Bu yolla kaybolan olay yinelenmez.
- En çok 16 açık araç ve 16 açık soru; en eskisi düşürülür. Düşürülen ya da başlangıcı kaybolan bir araç yüzünden hiçbir soru kapanmaz.
- Bir turun bitişi kaybolursa panel, yazı alanı hazır ve penceresi sessiz olana kadar `working` kalır. tmux çıktıyı bütün pencere için sayar; aynı pencerede yazmayı sürdüren başka bir panel onu orada tutabilir.
- Bir istek araç adı vermiyorsa ya da başka birinin kancası, istekle bitiş arasında aracın girdisini değiştiriyorsa soru, tur ya da alt ajan bitene kadar açık kalır. Gereğinden uzun gösterilen bir sorunun bedeli bir bakış, kaybolan bir sorunun bedeli bir saattir. Aynı anda aynı ad ve girdiyle yapılan iki çağrı tek soru sayılır.
- Kancalar birbirini geçebilir. Kaydın her bölümünün kendi zamanı vardır: önceki bir turun olayı soru ya da araç açmaz, önceki bir çağrının bitişi de sonraki bir soruyu yanıtlamaz.
- Kancaya `"async": true` eklemeyin. İki program da devam etmeden önce kancayı bekler; bir aracın başlangıcının bitişinden önce kalmasını bu sağlar.
- macOS, ilk kez çalışan bir programı yaklaşık bir saniye inceler. Kancanın süresi bundan kısadır; bu yüzden `kovan` daha önce çalışmadıysa kurulumdan ya da güncellemeden sonraki ilk olay orada eksik kalabilir.
- macOS bir sürecin başlangıcını olayların saatine göre değil takvime göre verir. Bir aracın programları başlangıçlarına göre bulunur; araç çalışırken bilgisayarın saati değiştirilirse o araç bitmiş görünebilir.
- Denenmeyenler: API hatası, dakikalarca çalışan bir araç, Codex'te alt ajanlar, kendiliğinden sıkıştırma.

<!-- en: 780a4500be10 -->
