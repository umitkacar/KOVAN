[KOVAN](../../README.tr.md) / [Belgeler](README.md) / [English](../workflows.md)

# İş tarifleri

Birden çok ajanı KOVAN 0.9 ile yürütmek için kopyalayıp yapıştırabileceğiniz tarifler: iş dağıtmak, alındığını görmek, bir durumu beklemek, görevi başka bir panele devretmek, sonucu incelemek ve yeniden başlatmadan sonra geri getirmek.

KOVAN **görevin bilgisini** kaydeder ve yönlendirir. Bir ajana asla komut yazmaz, model başlatmaz ve işin bittiğine karar vermez. Bunları siz ya da güvendiğiniz bir program yapar.

## İşi aktarmanın iki yolu

| | Devir | Flow |
| --- | --- | --- |
| Neyi taşır? | Bir görev başlığını, bir panelden ötekine | Bir görevi, kayıtlı ve uygun herhangi bir çalışana |
| Onay | Her devri siz kabul edersiniz | İşi düzenleyici kendisi dağıtır, çalışan aldığını bildirir |
| İlerleme | Yok, yalnızca başlık | görüldü, kabul edildi, başladı, yaşam işareti, soru ve yanıt, sonuç, doğrulama |
| En uygun olduğu yer | İki panel arasında ara sıra "şuna bir bakar mısın?" | Benzer işlerden oluşan bir kuyruk ve izlenebilir bir geçmiş |
| Komutlar | `task`, `handoff`, `accept`, `cancel`, `history`, `restore` | `kovan flow PROJE …` |
| Başvuru | [CLI (İngilizce)](../cli.md#handoff-journal) | [Flow](flow.md) |

## Bir kez hazırlayın

Bir çalışma alanı başlatın ve birkaç ajan penceresi açın:

```sh
kovan start studio
```

- `kovan start studio`: sıradan bir terminalde; yeni pencereler için Ctrl-b c

Aşağıdaki tarifleri **ikinci bir terminalde** çalıştırın; böylece yanlışlıkla bir ajana yazmazsınız. Kabuğunuzdaki iki küçük kısayol, sunucuyu ve oturumu sabit tutar:

```sh
studio() { kovan -L kovan -t studio "$@"; }
flow()   { kovan -L kovan flow studio "$@"; }
studio list
studio board --print
```

Örneklerdeki `%1`, `%2`, `%3` yerine `studio list` çıktısındaki gerçek kimlikleri yazın. Panel kimlikleri tek bir sunucuya aittir ve yeniden başlatınca değişir; emin değilseniz listeye yeniden bakın.

## İş dağıtma

### Çalışanları kaydedin

Çalışan, tek bir becerisi olan adlandırılmış bir paneldir. Her ajan panelini bir kez kaydedin:

```sh
flow enroll reader review %2
flow enroll builder build %3
flow status
```

- `flow status`: JSON olarak çalışanlar, kimin uygun olduğu ve işler

Bir çalışan ancak şunların hepsi doğruyken iş alır: etkin olmalı, istenen beceriye sahip olmalı, görevi veren kendisi olmamalı, panelinde görev başlığı ya da süren başka bir Flow görevi bulunmamalı ve ekranında KOVAN'ın tanıdığı **boş bir Claude ya da Codex satırı** görünmeli. Sıradan bir kabuk, örnek paneli, yazı alanında bekleyen bir taslak ya da kopyalama kipi uygun sayılmaz. Bir [etkinlik dosyası](../cli.md#activity-and-the-read-only-desk) kullanıyorsanız dosya da güncel olmalı ve o pencere için sıfır arka plan işi bildirmelidir. KOVAN paneli atamadan, kabulden ve başlamadan önce yeniden denetler.

### Görev verin

```sh
flow submit docs1 author review "Kurulum rehberini denetle"
```

`docs1` isteğinizin kimliği, `author` işi verenin adı, `review` ise istenen beceridir. Uygun çalışan yoksa görev **bekler**. Siz istemeden onu kimse dağıtmaz:

```sh
flow tick
flow watch author 600
```

- `flow tick`: bekleyen işi bir kez dağıtır
- `flow watch author 600`: 10 dakika boyunca dağıtmayı sürdürür ve yeni bildirimleri yazar

Aynı `submit` komutunu aynı kimlik ve değerlerle yinelemek güvenlidir; kayıtlı görevi gösterir. Aynı kimlik başka bir içerikle kabul edilmez.

## Alındığını bildirme

Çalışan taraf, gerçekten olan her adımı sırayla kaydeder. Deneme numarasını `flow show ID` çıktısından alın (1'den başlar).

```sh
flow mail reader
flow seen docs1 reader 1
flow accept docs1 reader 1
flow started docs1 reader 1
flow read docs1 reader 3
```

- `flow mail reader`: reader için okunmamış olaylar
- `flow seen docs1 reader 1`: teklif okundu
- `flow accept docs1 reader 1`: işi alır; `flow decline docs1 reader 1` almaz
- `flow started docs1 reader 1`: iş gerçekten başladı
- `flow read docs1 reader 3`: reader'ın 3 numaraya kadarki olaylarını okundu sayar

Kabul ve başlama, komutu yazanın sözüdür. Bir teklifin kaydedilmesi model başlatmaz. Sonra ajana ne yapacağını kendi panelinde siz söyleyin.

## İzleme ve yanıtlama

```sh
flow heartbeat docs1 reader 1
flow ask docs1 reader 1 "Hangi platform?"
flow answer docs1 author 1 "Linux masaüstü"
flow desk
flow show docs1
```

- `flow heartbeat docs1 reader 1`: çalışırken en az 5 dakikada bir
- `flow ask docs1 reader 1 "Hangi platform?"`: çalışan sorar; görev yanıt bekler
- `flow answer docs1 author 1 "Linux masaüstü"`: işi veren yanıtlar; görev yeniden sürer
- `flow desk`: yalnızca okunan canlı görünüm; Tab, Enter, Esc ve q
- `flow show docs1`: konuşmanın tamamı, JSON olarak

Kabul edilmiş ya da süren bir işten beş dakika yaşam işareti gelmezse bir sonraki `tick` ya da `watch` tek bir **stalled** (takıldı) olayı yazar. Hiçbir şey kendiliğinden yeniden denenmez.

| İhtiyaç | Komut |
| --- | --- |
| Bir çalışana yeni iş verilmesin | `flow pause reader` · sonra `flow resume reader` |
| Başlamamış işten vazgeçmek | `flow cancel docs1 author 1` |
| Süren işi durdurmak | İşi veren: `flow cancel docs1 author 1`, ardından çalışan: `flow stopped docs1 reader 1` |
| Gece bildirimleri susturmak (UTC) | `flow quiet author 22 7` · kaldırmak için `flow quiet author 0 0` |
| Bir çalışanın paneline gitmek | `flow jump reader` |

## Bir durumu bekleme

`kovan wait`, bir panel istenen durumlardan birine gelene ya da süre dolana kadar bekler. Odağı hiç değiştirmez.

```sh
studio wait %2 --until blocked,done --timeout-ms 600000 --json
case $? in
  0)   echo "oldu: paneli açıp bakın" ;;
  124) echo "süre doldu: paneli ve hedefi denetleyin" ;;
  *)   echo "hata: yinelemeden önce listeye yeniden bakın" ;;
esac
```

Geçerli durumlar `working`, `blocked`, `idle`, `done`, `down` ve `unknown`. Süre vermezseniz 30 saniye bekler. Sıradan bir kabuk `unknown` görünür; bu yüzden onda `idle` beklemek çoğu zaman süreyle biter. `unknown` durumunu yalnızca bilerek isteyin ve onu asla iş verme izni saymayın. Oturumun tamamı için gelen kutusunu okuyun:

```sh
studio inbox
kovan -L kovan inbox --all --json
kovan -L kovan inbox --all --stale
```

- `studio inbox`: sizi bekleyenler, bitenler ve bekleyen devirler
- `kovan -L kovan inbox --all --stale`: yalnızca dört saat ve daha uzun süredir bekleyen devirler

Kendi panelinde çalışan bir program durumunu açıkça bildirebilir. Bildirim 30 saniye sonra geçerliliğini yitirir:

```sh
kovan report codex working
kovan report clear
```

- `kovan report codex working`: o panelin içinde çalıştırın

## Görev devretme

```sh
studio task %1 "Ödeme yuvarlamasını doğrula"
studio lane %1 review
studio handoff %1 %2 --note "Sepet ve fiş toplamlarını karşılaştır" --stage verify --json
studio inbox
```

- `studio inbox`: devir kimliğiyle birlikte bekleyen bir satır gösterir

Gönderen panel görevini korur. Siz kabul edene kadar alıcı panelde bir şey değişmez. Aşamalar `discover`, `build` (varsayılan), `verify` ve `decide`. Gönderen panelin bir görev başlığı olmalı, alıcının olmamalıdır.

Neyi kabul edeceğinize bakın, sonra kabul edin. Bu, başlığı %2 paneline yazar:

```sh
studio history ID
studio accept ID
```

Ya da geri çevirin. Hiçbir panel değişmez:

```sh
studio cancel ID
```

Kabul yalnızca başlığı yazar. Alıcı paneli seçip ajana ne yapacağını kendiniz söyleyin.

Dört saatten uzun bekleyen bir istek, gelen kutusunda yaşı ve gecikme uyarısıyla görünür (JSON'da `needs_review`). Bunları `kovan inbox --all --stale` ile listeleyin, sonra her birini kendiniz kabul edin ya da geri çevirin. KOVAN eski bir isteği kendiliğinden kapatmaz.

## İnceleme

Değişikliğin kendisine bakın:

```sh
kovan review
kovan review --staged
kovan review --prs --repo OWNER/REPO
kovan review --pr 42 --repo OWNER/REPO
kovan review --open
kovan review --pr 42 --comments --wait
```

- `kovan review`: çalışma klasöründe izlenen dosyaların farkı, inceleme ekranında
- `kovan review --staged`: commit için hazırlanmış değişiklikler
- `kovan review --prs --repo OWNER/REPO`: açık pull request'ler, GitHub CLI ile
- `kovan review --open`: gönderilmiş dalı okur, siz evet yazınca bir pull request açar
- `kovan review --pr 42 --comments --wait`: ajan için; biri bir şey yazınca biter

Sonucu kaydedin. Flow'da çalışan bildirir, **üçüncü** bir ad doğrular:

```sh
flow result docs1 reader 1 ok "Kurulum denetimi geçti" "checks/install.log"
flow verify docs1 reviewer 1
```

Doğrusu buysa `ok` yerine `failed` ya da `partial` yazın. Kanıt alanı yalnızca bir metindir; Flow onu açmaz ve çalıştırmaz. Ne çalışan ne de işi veren kendi görevini doğrulayabilir.

Devirlerde, sonuç içinize sinince kartı taşıyın:

```sh
studio lane %2 done
studio task --clear %2
```

- `studio lane %2 done`: kartı taşır; `studio lane %2 auto` sütunu yine KOVAN'a bırakır
- `studio task --clear %2`: paneli bir sonraki görev için boşaltır

Sütunlar sizin plan görünümünüzdür. Ajanın durumunu değiştirmezler.

## Geri getirme ve kurtarma

### Yeniden başlatmadan sonra

Devir geçmişi ve Flow'un defteri, tmux'tan bağımsız olarak kullanıcı klasörünüzde durur.

```sh
kovan history
kovan start studio
studio list
studio restore ID %7
```

- `kovan history`: kaydedilmiş bütün devirler, çalışan sunucu olmasa bile
- `kovan start studio`: oturumu yeniden oluşturur
- `studio list`: boş bir panel bulmak için, diyelim ki %7
- `studio restore ID %7`: eskisine bağlı yeni bir kayıt; yalnızca saklanan başlığı kopyalar

Geri getirilen panel, başka bir ajanın konuşmasını devralmaz. Projeyi yeniden açın ve ajanınızı ayrıca sürdürün.

### Flow'da başarısız ya da kaybolan iş

| Durum | Yapın |
| --- | --- |
| Bir komutun yanıtı kayboldu | `flow show ID`, sonra aynı komutu harfi harfine yineleyin. Çelişen içerik kabul edilmez |
| İş alınmadı, vazgeçildi ya da başarısız veya eksik diye doğrulandı | `flow retry docs1 author 1 docs1b`, eskisine bağlı 2. denemeyi oluşturur |
| Bir çalışanın paneli değişti | İşinden vazgeçin ya da onu sonuçlandırın, sonra yeni paneli `flow enroll` ile kaydedin |
| Yarıda kalan devir | [Yarıda kalan devir](troubleshooting.md#yarıda-kalan-devir) bölümünü izleyin |

## Bilgisayarlar arasında

- Kaydedilmiş gelen kutularını çevrimdışı birleştirin: [`kovan fleet`](../cli.md#fleet).
- SSH ile bağlı bilgisayarlar için tek ray ve aralarında öneriler: [Makineler](machines.md).
- Tek bir Flow düzenleyicisini başka bir masaüstünden kullanın: `kovan flow --via machines.toml AD studio status` ([ayrıntılar](flow.md#başka-bir-masaüstünden-tek-düzenleyici)).
- Uzak bir bilgisayarda KOVAN'ı başlatın ya da sürdürün: `kovan remote --print build-box studio` SSH komutunu gösterir, `kovan remote build-box studio` çalıştırır.

Ayrıca bakın: [Masa](desk.md) · [Klavye](keyboard.md) · [Sorun giderme](troubleshooting.md)

<!-- en: 67caa8a6125e -->
