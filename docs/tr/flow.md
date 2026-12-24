[KOVAN](../../README.tr.md) / [İş tarifleri](workflows.md) / [English](../flow.md)

# Bir görevi istekten incelemeye izleyin

Flow, kişisel bir masaüstü kuyruğudur. Onu tek bir düzenleyici bilgisayarda, güvendiğiniz tek bir kullanıcı hesabıyla kullanın. İkinci bir bilgisayar aynı kuyruğu SSH ile kullanabilir. Bu yolda bulut hizmeti, API anahtarı ya da dışarıdan bir aracı yoktur.

## İlk görev

`kovan -L kovan -t studio list` çıktısından gerçek bir panel seçin ve aşağıdaki `%2` yerine onu yazın. Örnekler `kovan` adlı yönetilen bir tmux sunucusu varsayar; başka bir sunucuda adı her yerde değiştirin. Proje, çalışan, beceri ve görev adları 1–48 ASCII harf, rakam, alt çizgi ya da tireden oluşur ve tireyle başlayamaz.

```sh
kovan -L kovan flow studio enroll reader review %2
kovan -L kovan flow studio submit docs1 author review "Kurulum rehberini denetle"
kovan -L kovan flow studio desk
```

Masa iki saniyede bir yenilenir. **Tab** çalışanlarla görevler arasında geçer. **↑/↓** ile seçin, **Enter** ile konuşmayı açın, **Esc** ile dönün, **q** ile çıkın. Konuşmayı açmak okunmamış sayısını değiştirmez. Komutun çıktısını bir dosyaya yönlendirirseniz kısa bir özet yazar. JSON için `status` kullanın.

`submit`, bekleyen işi geliş sırasıyla yerleştirmeye çalışır. Uygun biri yoksa iş **bekler**. Yeniden bakmak için `tick` çalıştırın. On dakika boyunca dağıtım ve bildirim için başka bir terminalde `watch author 600` çalıştırın. Masa tek başına hiçbir işi dağıtmaz. Odağı bilerek değiştirmek için `jump reader` kullanın.

Bir çalışan etkin olmalı, aynı projeye ve beceriye kaydedilmiş olmalı, işi veren kendisi olmamalı, kayıtlı panelinde boşta durmalı, panelinde görev başlığı ve süren başka bir Flow işi bulunmamalıdır. KOVAN; tmux sunucusunun ömrünü, oturumu, pencereyi, paneli ve panelin sürecini birbirine bağlar. Atamadan, kabulden ve başlamadan önce panele ikinci kez bakar. Kopmuş ya da eskimiş bir gözlem yeterli sayılmaz. Beş saniyelik yaş sınırı yerel tarama içindir; ajan bildirimlerinin 30 saniyelik kendi sınırı vardır. Ne panel başlığı ne de "boşta" bildirimi tek başına yeter. Şimdilik yalnızca tanınan boş Codex ya da Claude yazı alanları uygundur. Sıradan kabuk, örnek paneli, belirsiz görünüm, ekranda duran bir kuyruk, yazılmakta olan bir taslak ya da kopyalama kipi uygun değildir. Panel değişirse açık işten vazgeçin ya da onu sonuçlandırın ve paneli açıkça yeniden kaydedin.

## Gerçek ilerlemeyi kaydedin

Bunlar, katılan kişinin ya da çalışana bağlı programın ayrı ayrı yaptığı adımlardır. Her komutu, anlattığı şey gerçekten olduğunda kullanın. Kaydedilmiş bir teklif model başlatmaz. Elle yazılan "başladı" kaydı, yazanın sözüdür.

```sh
kovan -L kovan flow studio mail reader
kovan -L kovan flow studio seen docs1 reader 1
kovan -L kovan flow studio accept docs1 reader 1
kovan -L kovan flow studio started docs1 reader 1
kovan -L kovan flow studio heartbeat docs1 reader 1
kovan -L kovan flow studio ask docs1 reader 1 "Hangi platform?"
kovan -L kovan flow studio answer docs1 author 1 "Linux masaüstü"
kovan -L kovan flow studio result docs1 reader 1 ok "Kurulum denetimi geçti" "checks/install.log"
kovan -L kovan flow studio show docs1
kovan -L kovan flow studio verify docs1 reviewer 1
```

Komutun verdiği deneme numarasını kullanın; ilk deneme 1'dir. Doğrulamayı yalnızca başka bir denetleyen kaydedebilir ve `verify`, denetleyenin kendi kayıtlı panelinin içinde çalışmalıdır: yazılan ad, o panelin kayıtlı olduğu ad olmalıdır. İşi yapan panel ve işi verenin panelleri reddedilir. `verify` yalnızca yereldir, `--via` ile kabul edilmez. Kimlik, panelin ortamından gelir (`TMUX`, `TMUX_PANE`); panelleri ayırır, insanları değil, ve aynı kullanıcının başka bir sürecine karşı kanıt sayılmaz. Denetleyen, kaydetmeden önce sonuca, özete ve kanıta gerçekten bakmalıdır. Kanıt yalnızca bir metindir; Flow bu alandaki dosyayı açmaz, komutu çalıştırmaz. Başarısız ya da eksik bir sonuç incelemeden sonra da saklanır. Çalışan ve denetleyen adlarının anlamı, güvenilen tek bir hesabın içindedir. Ayrı insanlar olduklarını kanıtlamazlar.

### Hangi sürüm için olduğunu söyleyin

```sh
kovan -L kovan flow studio result docs1 reader 1 ok "Kurulum denetimi geçti" "checks/install.log" --subject "$(git rev-parse HEAD)"
kovan -L kovan flow studio verify docs1 reviewer 1 --subject "$(git rev-parse HEAD)"
```

`--subject`, işin sürümünü sizin seçtiğiniz bir sözle adlandırır. Başka bir sürümün incelemesi reddedilir; sonuçta bu söz varken incelemede yoksa o da reddedilir. Sürümü olmayan bir sonuca denetleyen sürüm ekleyemez. İş, sonuçtan sonra değişirse yeni bir görev açın ya da yeniden deneyin. Flow iki sözü karşılaştırır, ne anlama geldiklerini bilmez. Git ile, incelenen son commit'in tam numarasını kullanın: araya başka bir şey girse de aynı kalır ve her yeni commit yeni bir inceleme ister.

O zaman `show` içinde `"review":"subject"` görünür. Sürüm yoksa, ya da defter bu seçenekten önceyse, `"review":"no version given"` yazar ve masa `VERIFIED` yerine `REVIEWED` gösterir.

Bu söz konuşmada, sonuçtan sonraki bir olay olarak durur. Bu yüzden güncelleme sırasında aynı deftere yazan eski bir KOVAN onu bozmaz. Eski bir KOVAN incelemeyi kaydederken bu sözü sormaz; böyle bir inceleme, sonuçta sürüm adı geçse bile `no version given` görünür.

### Kimin kimi beklediğini görün

`status` çıktısında `waiting` adlı bir liste vardır. `desk`, bir terminalde değilse ya da `--via` ile çalışıyorsa bu listeyi görevlerin altına yazar. En eskisi en başta durur:

```text
  WAITS FOR                 SINCE    TASK          TITLE
  a reviewer                14 min   docs1         Kurulum rehberini denetle
  origin author             3 min    docs2         SSS'yi incele
```

Bir teklif, atandığı andan başlayarak çalışanını bekler; görülmüş olsa da. Bir soru işi vereni, bir sonuç ise denetleyeni bekler. Süren iş, çalışanından beş dakika yaşam işareti gelmeyene kadar kimseyi beklemez. Liste, sıranın kimde olduğunu söyler; bir şeyin ters gittiğini söylemez.

| Durum | Yapın |
| --- | --- |
| Yanıt kayboldu | `show ID` ile sorun. Hiçbir şey göstermeyen bir bakıştan sonra da istek ulaşabilir; bu yüzden aynı görevi ilk kimliği ve değerleriyle yeniden verin: tek iş olarak kalır. Çelişen içerik reddedilir. Aynı sonuç, kayıtlı sonucu geri verir. `seen`, `accept`, `decline`, `started`, `cancel` ve `stopped` bir kez olur: aynı kişi yinelerse `this step is recorded already; look with show` ile, başka bir bilgisayardan `repeated` ile reddedilir. O zaman yeniden bakın, çünkü ilki ulaşmış olabilir. |
| Bildirimi okumak | `mail AD` okunmamış olayları verir. O alıcının olaylarını belirli bir numaraya kadar okundu saymak için `read ID AD NUMARA` kullanın. Okundu bilgisi, yeniden bağlanınca da kalır. |
| Sessiz saatler | `quiet AD 22 7`, `watch` çıktısını UTC 22:00 ile 07:00 arasında susturur. Gelen kutusu iletileri saklar. `quiet AD 0 0` ile kaldırın. `watch` yeniden başlatılınca okunmamış olayları bir daha gösterebilir. |
| Teklif kabul edilmedi | Atamadan beş dakika sonra teklif hâlâ `recorded` ya da `seen` durumundaysa, bir sonraki `tick` işi verene tek bir `unopened` olayı gönderir. Çalışanı ve geçen süreyi `mail AD` ile görün. Teklifi görüldü saymak süreyi baştan başlatmaz. Durum ve ayrılan yer değişmez. Çalışan hâlâ kabul edebilir ya da geri çevirebilir, işi veren vazgeçebilir. Yeniden denemenin kendi süresi vardır. |
| İlerleme yok | Kabul edilmiş ya da süren bir işten beş dakika yaşam işareti gelmezse bir sonraki `tick` tek bir takılma olayı yazar ve yeri tutmayı sürdürür. Açık bir soru, işi verenin yanıtını bekler. Kendiliğinden yeniden deneme olmaz. |
| Durdurmak | `pause AD` yeni atamayı ve başlamayı önler. `resume AD` bağlı hedefi denetler. Önde çalışan bir izleyiciyi Ctrl-C ile durdurun. Duraklatmak bir modelin sürecini bitirmez. |
| Almamak ya da vazgeçmek | `decline ID ÇALIŞAN DENEME` teklifi geri çevirir. `cancel ID VEREN DENEME` başlamamış işten vazgeçer. Süren iş için `stopped ID ÇALIŞAN DENEME` ya da dönen bir sonuç gerekir. Geç gelen sonuç, vazgeçilen denemeye bağlı kalır. |
| Yeniden denemek | İş alınmadıysa, vazgeçildiyse ya da başarısız olduğu doğrulandıysa `retry ID VEREN DENEME YENİ_ID` kullanın. Bağlı iş daha yüksek bir deneme numarası alır. Zaten yeniden denenmiş bir iş ikinci kez dallanamaz. |
| Başarısızlığı bildirmek | `ok` yerine `failed` ya da `partial` yazın ve eldeki kanıtı ekleyin. Terminalin yeniden boşa çıkması hiçbir zaman başarı olarak kaydedilmez. |

## İsteğe bağlı sayım çalışanı

Uygun başka bir paneli `inventory` becerisiyle kaydedin, bir sayım işi verin ve `serve` komutunu ayrı bir terminalde, önde çalıştırın. Bu yerleşik çalışan yalnızca bu bilgisayardaki panelleri sayar. Başladığını kendi içinde kaydeder, panel sayısını ve zaman damgalı bir kimlik bilgisini döndürür. Panele yazmaz, başlığı kod olarak çalıştırmaz, dışarıdaki bir modeli uyandırmaz ve başka hiçbir işe izin vermez.

```sh
kovan -L kovan flow studio enroll scout inventory %3
kovan -L kovan flow studio submit scan1 author inventory "Çalışma alanındaki panelleri say"
kovan -L kovan flow studio serve scout 30
kovan -L kovan flow studio mail author
```

`watch` da `serve` de 1–3600 saniye çalışır ve çalışırken dağıtımı yeniler. Sayım işini yalnızca `serve` yapar. Kalıcı bir hizmet kurulmaz.

## Başka bir masaüstünden tek düzenleyici

Açıkça güvendiğiniz bir [makineler dosyası](machines.md) ve iki uçta da aynı KOVAN sürümünü kullanın. Bir proje için tek bir yetkili uç seçin.

```sh
kovan flow --via machines.toml east studio status
kovan flow --via machines.toml east studio submit docs2 author review "SSS'yi incele"
kovan flow --via machines.toml east studio show docs2
```

İstek, var olan makine kanalından, boyutu sınırlı JSON olarak standart girdiyle gider. Çağıran taraf yanıtı kabul etmeden önce sürümü, geri okunan değerleri ve görevin kimliğini denetler. Uca ulaşılamıyorsa ya da yanıt uymuyorsa sonuç doğrulanmamıştır; yeniden denemeden önce asıl uca bakın. Her adımda aynı düzenleyiciyi kullanın. Bu yoldan `desk` tek bir özet yazar. Etkileşimli masayı, `jump` komutunu ve izleyicileri düzenleyicinin kendi bilgisayarında çalıştırın.

## Saklama ve sınırlar

Kullanıcıya özel klasörde, ayrı duran devir defterinin yanında `flow-v1.json` bulunur. Yazanlar durum kilidini en çok bir saniye bekler. Dışarıya bakan gözlemler kilidin dışında yapılır. Flow yazmadan önce anlık görüntüyü yeniden denetler ve başka biri değiştirdiyse yeniden dener. Yazma, diske işlenmiş geçici bir dosyayla ve tek adımda değiştirmeyle yapılır. Kopyalama, birden çok düzenleyici arasında çakışma çözme, kendiliğinden silme ya da çıkıştan sonra çalışan bir süreç yoktur. Bu klasörü yerel bir diskte tutun. Görev metni, sorular ve kanıt bilgisi düz yazıdır ve kabuk geçmişinde de görünebilir; gizli bilgi ve konuşma dökümü yazmayın. Projeler, kayıtları ve yönlendirmeyi bu hesabın içinde ayırır. Farklı güven sınırları için farklı hesaplar kullanın.

[Gerçek terminal senaryosu](../../tests/flow.sh) · [Yinelenen teslim ölçümü](../../tests/flow_race.py) · [Kaynak](../../src/mux/machines/flow.rs)

<!-- en: 6294bc110877 -->
